//! `import::plan` on which file a base is read from, whom it governs, and what its rows say when
//! only some of the configs that extend it use a value.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lent-{name}"));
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

fn over(rest: &str) -> String {
    format!("{{\"overrides\": [{rest}]}}")
}

#[test]
fn a_file_another_tool_lints_does_not_make_a_base_live() {
    let ruff = "line-length = 130\n[lint.per-file-ignores]\n\"tests/**\" = [\"F401\"]\n";
    let files = [
        ("config/ruff.toml", ruff),
        ("config/webpack.js", ""),
        ("zeta/ruff.toml", "extend = \"../config/ruff.toml\"\nline-length = 99\n"),
        ("zeta/a.py", ""),
    ];
    let plan = planned("kinds", &files);
    assert_eq!(fact(&plan, "format.line-length").as_deref(), Some("99"));
    assert_eq!(exempted(&plan), [""; 0]);
}

#[test]
fn a_row_says_imported_when_any_config_uses_the_value() {
    let root = r#"{"formatter": {"enabled": false, "indentStyle": "space", "indentWidth": 7}}"#;
    let nested = r#"{"extends": "//", "formatter": {"enabled": true}}"#;
    let files = [
        ("biome.json", root),
        ("pkg/biome.json", nested),
        ("pkg/a.ts", ""),
        ("a.ts", ""),
    ];
    let plan = planned("lent", &files);
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("7"));
    let row = outcomes(&plan, "biome.json", "formatter.indentWidth");
    assert!(matches!(row.as_slice(), [Outcome::Imported(_)]), "{row:?}");
    let files = [
        ("base.toml", "[lint.isort]\nknown-first-party = [\"basepkg\"]\n"),
        (
            "a/ruff.toml",
            "extend = \"../base.toml\"\n[lint.isort]\nknown-first-party = [\"apkg\"]\n",
        ),
        ("b/ruff.toml", "extend = \"../base.toml\"\n"),
        ("a/a.py", ""),
        ("b/a.py", ""),
    ];
    let row = outcomes(&planned("lists", &files), "base.toml", "lint.isort.known-first-party");
    assert!(matches!(row.as_slice(), [Outcome::Imported(_)]), "{row:?}");
}

#[test]
fn a_base_is_read_as_its_tool_reads_it() {
    let files = |base: &'static str| {
        [
            ("ruff.toml", "extend = \"ruff.base\"\n"),
            ("ruff.base", base),
            ("a.py", ""),
        ]
    };
    let plan = planned("name", &files("line-length = 111\n"));
    assert_eq!(fact(&plan, "format.line-length").as_deref(), Some("111"));
    let plan = planned("broken", &files("line-length = \n"));
    assert!(matches!(
        outcomes(&plan, "ruff.toml", "extend").as_slice(),
        [Outcome::NotCarried(_)]
    ));
    assert!(plan.read[0].partial, "the report warns before it says to delete");
    let bare = [
        ("ruff.toml", "extend = \"pyproject.toml\"\n"),
        ("pyproject.toml", "[project]\nname = \"a\"\n"),
        ("a.py", ""),
    ];
    let plan = planned("bare", &bare);
    assert!(
        plan.rows.iter().all(|r| r.source == Path::new("ruff.toml")),
        "{:#?}",
        plan.rows
    );
    assert_eq!(plan.read.len(), 1);
}

#[test]
fn another_tools_broken_config_hides_no_files() {
    let ui = over(r#"{"includes": ["tpl/**"], "linter": {"rules": {"suspicious": {"noDebugger": "off"}}}}"#);
    let files = [
        ("app/biome.json", r#"{"extends": ["../ui/biome.json"]}"#),
        ("app/a.ts", ""),
        ("ui/biome.json", &ui),
        ("ui/tpl/t.ts", ""),
        ("ui/tpl/pyproject.toml", "name = {{ x }}\n"),
    ];
    assert_eq!(
        exempted(&planned("hides", &files)),
        ["biome/lint/suspicious/noDebugger ui/tpl/**"]
    );
}
