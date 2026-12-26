//! `import::plan` finds the config Prettier would, and knows its defaults. The cases
//! are ones where an import once differed from what `prettier.resolveConfig` gives, over about
//! 2,300 generated layouts of Prettier 1.19, 2.8 and 3.10.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("prettier-{name}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let listed: Vec<PathBuf> = files.iter().map(|(p, _)| PathBuf::from(p)).collect();
    plan(&Config::default(), &dir, &listed, true).unwrap()
}

/// The value written at `[external.<tool>] <at>`.
fn fact(plan: &Plan, at: &str) -> Option<String> {
    let found = plan.facts.iter().find(|f| f.at.join(".") == at);
    found.map(|f| f.value.to_string())
}

fn exempted(plan: &Plan) -> Vec<String> {
    plan.exemptions
        .iter()
        .map(|e| format!("{} {}", e.rule, e.path))
        .collect()
}

/// The outcomes of one setting of one file.
fn outcomes(plan: &Plan, source: &str, key: &str) -> Vec<Outcome> {
    let of = plan
        .rows
        .iter()
        .filter(|r| r.source == Path::new(source) && r.key.join(".") == key);
    of.map(|r| r.outcome.clone()).collect()
}

const THREE: (&str, &str) = ("package.json", r#"{"devDependencies": {"prettier": "^3.0.0"}}"#);

#[test]
fn a_nested_biome_config_leaves_the_root_to_prettier() {
    let files = [
        THREE,
        (".prettierrc", r#"{"singleQuote": true}"#),
        (".editorconfig", "[*]\nindent_size = 4\n"),
        ("src/a.ts", ""),
        (
            "tools/gen/biome.json",
            r#"{"root": false, "formatter": {"useEditorconfig": true}}"#,
        ),
        ("tools/gen/x.ts", ""),
    ];
    let plan = planned("nested", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"));
    assert_eq!(outcomes(&plan, ".editorconfig", "*.indent_size").len(), 1);
    // A root config that formats is the style in use, and Prettier's defaults are nobody's.
    let files = [THREE, ("biome.json", "{}"), ("a.ts", "")];
    assert_eq!(planned("root", &files).facts, []);
}

#[test]
fn defaults_are_not_taken_from_a_config_that_was_not_read() {
    let unread = [
        (".prettierrc", "\"@acme/prettier\"\n"),
        ("prettier.config.js", "export default { useTabs: true };\n"),
        (".prettierrc.json5", "{ useTabs: true }\n"),
    ];
    for config in unread {
        let plan = planned("unread", &[THREE, config, ("a.ts", "")]);
        assert_eq!(plan.facts, [], "{}", config.0);
        assert!(
            matches!(outcomes(&plan, "package.json", "").as_slice(), [Outcome::NotCarried(_)]),
            "{:#?}",
            plan.rows
        );
    }
}

#[test]
fn prettier_1_has_defaults_of_its_own() {
    let one = ("package.json", r#"{"devDependencies": {"prettier": "~1.19.0"}}"#);
    let plan = planned("one", &[one, ("a.ts", "")]);
    assert_eq!(fact(&plan, "format.trailing-commas").as_deref(), Some("\"none\""));
    assert_eq!(fact(&plan, "format.arrow-parentheses").as_deref(), Some("\"asNeeded\""));
    assert_eq!(exempted(&plan), [""; 0]);
}

#[test]
fn the_nearest_config_of_the_directory_prettier_is_in_decides() {
    let tabs = ("prettier.config.js", "module.exports = { useTabs: true };\n");
    // Beside another nested Prettier config and an unrelated Biome one, the root has its defaults.
    let nested = [
        THREE,
        ("examples/.prettierrc", "{\"semi\": false}"),
        ("docs/biome.json", "{}"),
        ("a.ts", ""),
    ];
    assert_eq!(
        fact(&planned("nearest", &nested), "format.indent-style").as_deref(),
        Some("\"space\"")
    );
    let package = [
        ("web/package.json", THREE.1),
        ("web/.prettierrc", "{}"),
        ("tools/biome.json", "{}"),
        ("web/a.ts", ""),
    ];
    assert_eq!(
        fact(&planned("nearest", &package), "format.indent-style").as_deref(),
        Some("\"space\"")
    );
    // An unread one above it is still its config, and beats `.editorconfig`.
    let above = [
        ("web/package.json", THREE.1),
        tabs,
        (".editorconfig", "[*]\nindent_size = 3\n"),
        ("web/a.ts", ""),
    ];
    assert_eq!(planned("nearest", &above).facts, []);
}

#[test]
fn of_two_prettier_configs_in_one_directory_one_is_read() {
    let program = ("prettier.config.mjs", "export default { useTabs: true };\n");
    let plan = planned(
        "two",
        &[THREE, (".prettierrc", "{\"semi\": false}"), program, ("a.ts", "")],
    );
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    let why = outcomes(&plan, program.0, "");
    assert!(
        matches!(why.as_slice(), [Outcome::NotCarried(w)] if w.contains("reads .prettierrc instead")),
        "{why:?}"
    );
    let plan = planned(
        "two",
        &[THREE, (".prettierrc.toml", "semi = false\n"), program, ("a.ts", "")],
    );
    assert_eq!(plan.facts, [], "`.prettierrc.toml` comes last");
}

#[test]
fn a_config_of_nothing_is_still_a_config() {
    let files = [
        ("web/package.json", THREE.1),
        ("web/.prettierrc", "{}"),
        (".editorconfig", "[*]\nindent_size = 4\n"),
        ("zed/deep/.prettierrc", "{\"tabWidth\": 8}"),
        ("web/a.ts", ""),
        ("zed/deep/b.ts", ""),
    ];
    assert_eq!(
        fact(&planned("empty", &files), "format.indent-width").as_deref(),
        Some("4")
    );
}

#[test]
fn a_root_program_is_the_config_though_nothing_there_depends_on_prettier() {
    let files = [
        ("prettier.config.js", "module.exports = { useTabs: true };\n"),
        ("web/.prettierrc", "{\"semi\": false}"),
        ("a.ts", ""),
        ("web/a.ts", ""),
    ];
    assert_eq!(fact(&planned("program", &files), "format.indent-style"), None);
}

#[test]
fn pnpm_has_places_of_its_own() {
    let catalog = [
        ("package.json", r#"{"devDependencies": {"prettier": "catalog:"}}"#),
        ("pnpm-workspace.yaml", "catalog:\n  prettier: ^2.8.0\n"),
        ("a.ts", ""),
    ];
    let trailing = fact(&planned("catalog", &catalog), "format.trailing-commas");
    assert_eq!(trailing.as_deref(), Some("\"es5\""));
    let yaml = "devDependencies:\n  prettier: ^3.0.0\nprettier:\n  useTabs: true\n";
    let files = [
        ("package.yaml", yaml),
        (".prettierrc", "{\"semi\": false}"),
        ("a.ts", ""),
    ];
    let plan = planned("yaml", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"tab\""));
    assert_eq!(fact(&plan, "format.semicolons"), None);
}
