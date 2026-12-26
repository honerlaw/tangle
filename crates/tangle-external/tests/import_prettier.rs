//! `import::plan` finds the config Prettier would and reads `.editorconfig` as it does. The cases
//! are ones where an import once differed from what `prettier.resolveConfig` gives, over about
//! 1,170 generated layouts of Prettier 1.19, 2.8 and 3.10.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("prettier-{name}"));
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

/// The width, style and quotes imported from an `.editorconfig`, beside one script.
fn from_editorconfig(text: &str, script: &str, biome: bool) -> [Option<String>; 3] {
    let config = if biome {
        ("biome.json", r#"{"formatter": {"useEditorconfig": true}}"#)
    } else {
        THREE
    };
    let plan = planned("editorconfig", &[config, (".editorconfig", text), (script, "")]);
    ["format.indent-width", "format.indent-style", "format.quote-style"].map(|at| fact(&plan, at))
}

#[test]
fn editorconfig_is_read_as_each_formatter_reads_it() {
    let some = |s: &str| Some(s.to_string());
    let (space, tab, single) = (some("\"space\""), some("\"tab\""), some("\"single\""));
    let read = |keys: &str, biome| from_editorconfig(&format!("[*]\n{keys}"), "a.ts", biome);
    assert_eq!(
        read("indent_size = 2\ntab_width = 4\n", false),
        [some("4"), space.clone(), None]
    );
    assert_eq!(
        read("indent_style = space\nindent_size = 2\ntab_width = 4\n", false)[0],
        some("2")
    );
    assert_eq!(read("indent_size = tab\n", false), [None, tab, None]);
    assert_eq!(read("quote_type = single\n", false), [None, space, single]);
    // Biome knows neither `tab_width` nor `quote_type`.
    assert_eq!(
        read("indent_size = 2\ntab_width = 4\nquote_type = single\n", true),
        [some("2"), None, None]
    );
}

#[test]
fn editorconfig_is_read_for_the_scripts_there_are() {
    let text = "[*]\nindent_size = 2\n[*.tsx]\nindent_size = 4\n[*.md]\nindent_size = 8\n";
    assert_eq!(from_editorconfig(text, "a.tsx", false)[0].as_deref(), Some("4"));
    assert_eq!(from_editorconfig(text, "a.ts", false)[0].as_deref(), Some("2"));
    assert_eq!(
        from_editorconfig("[*.mjs]\nindent_size = 3\n", "a.mjs", false)[0].as_deref(),
        Some("3")
    );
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
