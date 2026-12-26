//! `import::plan` where one setting switches another: Biome's two formatter switches, a later
//! override, a base one config overrides and another uses.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("switches-{name}"));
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
fn javascripts_formatter_switch_wins_over_the_general_one() {
    let text = r#"{"formatter": {"enabled": false, "indentStyle": "space"},
        "javascript": {"formatter": {"enabled": true, "quoteStyle": "single"}}}"#;
    let files = [("biome.json", text), (".prettierrc", "{\"tabWidth\": 4}"), ("a.ts", "")];
    let plan = planned("on", &files);
    assert_eq!(fact(&plan, "format.indent-style").as_deref(), Some("\"space\""));
    assert_eq!(fact(&plan, "format.quote-style").as_deref(), Some("\"single\""));
    assert!(matches!(
        outcomes(&plan, "biome.json", "formatter.enabled").as_slice(),
        [Outcome::AlreadySo(_)]
    ));
    let off = r#""includes": ["gen/**"], "formatter": {"enabled": false}"#;
    let both = over(&format!(
        "{{{off}, \"javascript\": {{\"formatter\": {{\"enabled\": true}}}}}}"
    ));
    assert_eq!(
        exempted(&planned("stays", &[("biome.json", &both), ("gen/a.ts", "")])),
        [""; 0]
    );
    let alone = over(&format!("{{{off}}}"));
    let plan = planned("alone", &[("biome.json", &alone), ("gen/a.ts", "")]);
    assert_eq!(exempted(&plan), ["biome/format gen/**"]);
}

#[test]
fn a_later_group_undoes_only_its_own_rules() {
    let off = r#"{"includes": ["gen/**"], "linter": {"rules": {"suspicious": {"noDebugger": "off"}}}}"#;
    let then = |group: &str| {
        let later = format!("{{\"includes\": [\"gen/x/**\"], \"linter\": {{\"rules\": {{\"{group}\": \"on\"}}}}}}");
        let text = over(&format!("{off}, {later}"));
        exempted(&planned("group", &[("biome.json", &text), ("gen/a.ts", "")]))
    };
    assert_eq!(then("style"), ["biome/lint/suspicious/noDebugger gen/**"]);
    assert_eq!(then("suspicious"), [""; 0]);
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
fn a_shared_prettier_config_is_named_and_warned_of() {
    for (file, text) in [
        (".prettierrc", "\"@acme/prettier\"\n"),
        ("package.json", "{\"prettier\": \"@acme/prettier\"}"),
    ] {
        let plan = planned("shared", &[(file, text), ("a.ts", "")]);
        let named = |r: &&tangle_external::import::Row| matches!(&r.outcome, Outcome::NotCarried(w) if w.contains("shared config"));
        assert_eq!(plan.rows.iter().filter(named).count(), 1, "{:#?}", plan.rows);
        assert!(plan.read.iter().any(|r| r.partial));
    }
}

#[test]
fn a_rule_option_in_an_old_shape_is_not_carried() {
    let rule = |options: &str| {
        format!(
            "{{\"linter\": {{\"rules\": {{\"style\": {{\"noRestrictedGlobals\": {{\"level\": \"error\", \"options\": {options}}}}}}}}}}}"
        )
    };
    let of = |options| {
        planned("shape", &[("biome.json", &rule(options)), ("a.ts", "")])
            .facts
            .len()
    };
    assert_eq!(of("{\"deniedGlobals\": [\"event\"]}"), 0);
    assert_eq!(of("{\"deniedGlobals\": {\"event\": \"use the argument\"}}"), 1);
}

#[test]
fn a_ty_override_without_files_is_everywhere() {
    let text = "[[overrides]]\nrules = { invalid-assignment = \"ignore\" }\n";
    let plan = planned("ty", &[("ty.toml", text), ("a.py", "")]);
    assert!(
        matches!(&plan.rows[0].outcome, Outcome::NotCarried(w) if w.contains("everywhere")),
        "{:?}",
        plan.rows
    );
}
