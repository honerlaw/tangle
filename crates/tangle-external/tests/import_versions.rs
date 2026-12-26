//! `import::plan` on what depends on a tool's version: Prettier's defaults, and names Ruff changed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    // Tests run at once, and more than one may plan under the same name.
    static PLANNED: AtomicUsize = AtomicUsize::new(0);
    let n = PLANNED.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("versions-{name}-{n}"));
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
fn prettier_1_has_defaults_of_its_own() {
    let one = ("package.json", r#"{"devDependencies": {"prettier": "~1.19.0"}}"#);
    let plan = planned("one", &[one, ("a.ts", "")]);
    assert_eq!(fact(&plan, "format.trailing-commas").as_deref(), Some("\"none\""));
    assert_eq!(fact(&plan, "format.arrow-parentheses").as_deref(), Some("\"asNeeded\""));
    assert_eq!(exempted(&plan), [""; 0]);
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

#[test]
fn yarn_and_bun_have_catalogs_too() {
    let wants = r#"{"devDependencies": {"prettier": "catalog:"}}"#;
    let bun = r#"{"workspaces": {"catalog": {"prettier": "^2.8.0"}}}"#;
    let places = [
        ("package.json", bun),
        (".yarnrc.yml", "catalog:\n  prettier: ^2.8.0\n"),
        (
            "web/pnpm-workspace.yaml",
            "catalogs:\n  default:\n    prettier: ^2.8.0\n",
        ),
    ];
    for place in places {
        let plan = planned("catalogs", &[place, ("web/package.json", wants), ("web/a.ts", "")]);
        assert_eq!(
            fact(&plan, "format.trailing-commas").as_deref(),
            Some("\"es5\""),
            "{}",
            place.0
        );
    }
}

#[test]
fn line_endings_left_as_they_are_cannot_be_carried() {
    let plan = planned(
        "endings",
        &[THREE, (".prettierrc", "{\"endOfLine\": \"auto\"}"), ("a.ts", "")],
    );
    assert_eq!(fact(&plan, "format.line-ending"), None);
    let rows = outcomes(&plan, ".prettierrc", "endOfLine");
    assert!(matches!(rows.as_slice(), [Outcome::NotCarried(_)]), "{rows:?}");
}

#[test]
fn a_renamed_ruff_code_is_exempted_by_its_name_now() {
    let old = |code: &str| {
        let ruff = format!("[lint.per-file-ignores]\n\"a.py\" = [\"{code}\"]\n");
        exempted(&planned("renamed", &[("ruff.toml", &ruff), ("a.py", "")]))
    };
    assert_eq!(old("TCH003"), ["ruff/TC003 **/a.py"]);
    // `TC006` is another rule, which the config leaves on.
    assert_eq!(old("TCH006"), ["ruff/TC010 **/a.py"]);
    assert_eq!(old("PGH001"), ["ruff/S307 **/a.py"]);
    assert_eq!(old("M001"), ["ruff/RUF100 **/a.py"]);
}

#[test]
fn an_option_is_carried_where_the_version_has_it() {
    let both = "{\"jsxBracketSameLine\": true, \"bracketSameLine\": false}";
    let read = |version: &str| {
        let package = format!("{{\"devDependencies\": {{\"prettier\": \"{version}\"}}}}");
        let plan = planned(
            "bracket",
            &[("package.json", &package), (".prettierrc", both), ("a.tsx", "")],
        );
        fact(&plan, "format.bracket-same-line")
    };
    assert_eq!(read("^1.19.0").as_deref(), Some("true"));
    assert_eq!(read("2.3.2").as_deref(), Some("true"));
    assert_eq!(read("^2.3.0").as_deref(), Some("false"));
    assert_eq!(read("^3.0.0").as_deref(), Some("false"));
}

#[test]
fn prettier_1_line_endings_that_are_set_are_settled() {
    let one = ("package.json", r#"{"devDependencies": {"prettier": "^1.19.0"}}"#);
    let left = |config: (&str, &str)| {
        let plan = planned("settled", &[one, config, ("a.ts", "")]);
        let said = plan.rows.iter().filter_map(|r| r.item.as_deref());
        said.filter(|i| i.contains("endOfLine")).count()
    };
    assert_eq!(left((".prettierrc", "{\"endOfLine\": \"lf\"}")), 0);
    assert_eq!(left((".editorconfig", "[*]\nend_of_line = lf\n")), 0);
    assert_eq!(left((".prettierrc", "{\"semi\": false}")), 1);
    assert_eq!(left((".editorconfig", "[*.bat]\nend_of_line = crlf\n")), 1);
}

#[test]
fn an_option_no_formatter_here_has_is_not_carried_beside_biome_either() {
    let biome = ("biome.json", r#"{"formatter": {"indentStyle": "space"}}"#);
    let old = (
        ".prettierrc",
        r#"{"jsxBracketSameLine": true, "singleAttributePerLine": true}"#,
    );
    let plan = planned("both", &[THREE, biome, old, ("a.tsx", "")]);
    assert_eq!(fact(&plan, "format.bracket-same-line"), None);
    let rows = outcomes(&plan, ".prettierrc", "singleAttributePerLine");
    assert!(
        matches!(rows.as_slice(), [Outcome::NotCarried(w)] if w.starts_with("tangle has no")),
        "{rows:?}"
    );
}
