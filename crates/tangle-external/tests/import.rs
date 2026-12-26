//! `import::plan`: every setting is answered for exactly once, and an exemption never covers a
//! file its config did not, compared with the pinned tools themselves.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

fn tree(name: &str, files: &[(&str, &str)]) -> (PathBuf, Vec<PathBuf>) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("plan-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    (dir, files.iter().map(|(p, _)| PathBuf::from(p)).collect())
}

fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let (dir, listed) = tree(name, files);
    plan(&Config::default(), &dir, &listed, true).unwrap()
}

/// Every setting of a config: each key with no table below it, and each entry of a rule list.
fn leaves(value: &serde_json::Value, key: String, out: &mut Vec<String>) {
    use serde_json::Value::{Array, Object};
    let join = |k: &str| {
        if key.is_empty() {
            k.to_string()
        } else {
            format!("{key}.{k}")
        }
    };
    match value {
        Object(map) if !map.is_empty() => map.iter().for_each(|(k, v)| leaves(v, join(k), out)),
        Array(items) if !items.is_empty() && items.iter().all(serde_json::Value::is_object) => {
            items
                .iter()
                .enumerate()
                .for_each(|(n, v)| leaves(v, join(&n.to_string()), out));
        }
        _ => out.push(key),
    }
}

const RUFF: &str = r#"
line-length = 100
target-version = "py311"
preview = true
extend-exclude = ["vendor"]
made-up = 1
[lint]
select = ["E", "F", "COM812"]
ignore = ["D203", "E501"]
fixable = ["ALL", "F401"]
external = ["V101", "V102"]
[lint.per-file-ignores]
"tests/*" = ["S101", "D", "ISC001"]
"test_*.py" = ["S101"]
"!lib/*.py" = ["F401"]
[lint.mccabe]
max-complexity = 12
[lint.pydocstyle]
convention = "google"
[lint.flake8-tidy-imports.banned-api]
"typing.Any".msg = "no"
"os.system".msg = "no"
[format]
quote-style = "single"
exclude = ["migrations", "gen/*.py"]
"#;
const BIOME: &str = r#"{
  "$schema": "x", "root": true,
  "vcs": {"enabled": true, "clientKind": "git"},
  "files": {"includes": ["**", "!dist"]},
  "formatter": {"enabled": true, "indentStyle": "space", "lineWidth": 100, "attributePosition": "auto"},
  "javascript": {"formatter": {"lineWidth": 110, "quoteStyle": "single"}, "globals": ["x"]},
  "json": {"formatter": {"enabled": false}},
  "assist": {"enabled": false},
  "linter": {"enabled": true, "domains": {"react": "all"}, "rules": {
    "recommended": true, "a11y": "off", "correctness": {"recommended": false},
    "suspicious": {"noConsole": "off", "noConsoleLog": "off", "noExplicitAny": {"level": "warn", "options": {}},
      "noImportCycles": "off"},
    "style": {"noRestrictedImports": {"level": "error", "options": {"paths": {"lodash": "no"}}},
      "useNamingConvention": {"level": "off", "fix": "safe", "options": {"strictCase": false}}}}},
  "overrides": [
    {"includes": ["**/*.test.ts"], "linter": {"rules": {"suspicious": {"noExplicitAny": "off", "noEmptyBlock": {"level": "off"}}, "style": "off"}}},
    {"includes": ["**/*.gen.ts"], "formatter": {"enabled": false, "lineWidth": 200}, "linter": {"enabled": false}}
  ]
}"#;
const TY: &str = "[environment]\npython-version = \"3.11\"\nextra-paths = [\"x\"]\n[rules]\nunresolved-import = \"ignore\"\n\
invalid-return-type = \"warn\"\n[[overrides]]\ninclude = [\"tests/**\"]\nexclude = []\n[overrides.rules]\ninvalid-assignment = \"ignore\"\n";

#[test]
fn every_setting_is_answered_for_exactly_once() {
    let files = [
        ("ruff.toml", RUFF),
        ("biome.json", BIOME),
        ("ty.toml", TY),
        (
            "rustfmt.toml",
            "max_width = 100\nedition = \"2021\"\nimports_granularity = \"Crate\"\n",
        ),
        (
            "clippy.toml",
            "msrv = \"1.80\"\ndisallowed-names = [\"x\"]\ntoo-many-lines-threshold = 1\n",
        ),
        (
            ".prettierrc.json",
            "{\"semi\": false, \"endOfLine\": \"lf\", \"plugins\": [], \"overrides\": [{\"files\": \"*.md\", \"options\": {\"semi\": true}}]}",
        ),
        (
            ".github/actionlint.yaml",
            "self-hosted-runner:\n  labels: [big]\nconfig-variables: null\npaths:\n  a.yml:\n    ignore: [x]\n",
        ),
        (
            ".squawk.toml",
            "pg_version = 16\nassume_in_transaction = true\nexcluded_rules = [\"x\", \"y\"]\nupload_to_github = false\n",
        ),
        ("a.py", ""),
        ("a.ts", ""),
        ("a.rs", ""),
        ("Cargo.toml", "[package]\nname = \"a\"\n"),
        (".github/workflows/ci.yml", "on: push\n"),
        ("db/migrations/1.sql", ""),
    ];
    let plan = planned("once", &files);
    for (name, text) in &files[..8] {
        let doc: serde_json::Value = match name.rsplit('.').next().unwrap() {
            "toml" => serde_json::to_value(toml::from_str::<toml::Table>(text).unwrap()).unwrap(),
            "json" => serde_json::from_str(text).unwrap(),
            _ => tangle_external::kustomize::load_all(text).unwrap().remove(0),
        };
        let mut settings = Vec::new();
        leaves(&doc, String::new(), &mut settings);
        let rows: Vec<_> = plan.rows.iter().filter(|r| r.source == Path::new(name)).collect();
        for s in &settings {
            let answers: Vec<_> = rows
                .iter()
                .filter(|r| {
                    let key = r.key.join(".");
                    &key == s || s.strip_prefix(&key).is_some_and(|rest| rest.starts_with('.'))
                })
                .collect();
            let entries: BTreeSet<_> = answers.iter().map(|r| &r.item).collect();
            assert!(!answers.is_empty(), "{name}: nothing says what became of {s}");
            assert_eq!(
                answers.len(),
                entries.len(),
                "{name}: {s} is answered twice: {answers:#?}"
            );
            let list = answers[0].item.is_some();
            assert!(list || answers.len() == 1, "{name}: {s}: {answers:#?}");
        }
        for r in rows.iter().filter(|r| !r.key.is_empty()) {
            let key = r.key.join(".");
            assert!(
                settings.iter().any(|s| s.starts_with(&key)),
                "{name}: {key} is no setting"
            );
        }
    }
    let row = |key: &str, item: Option<&str>| {
        let found = plan
            .rows
            .iter()
            .find(|r| r.key.join(".") == key && r.item.as_deref() == item);
        found
            .unwrap_or_else(|| panic!("no row for {key} {item:?}"))
            .outcome
            .clone()
    };
    let ignores = |c: &str| row("lint.per-file-ignores.tests/*", Some(c));
    assert!(matches!(ignores("S101"), Outcome::Exempted(_)));
    assert!(matches!(ignores("D"), Outcome::NotCarried(_)), "a group of rules");
    assert!(
        matches!(ignores("ISC001"), Outcome::AlreadySo(_)),
        "a rule tangle leaves off"
    );
    assert!(matches!(row("lint.ignore", Some("D203")), Outcome::AlreadySo(_)));
    assert!(
        matches!(row("lint.ignore", Some("E501")), Outcome::NotCarried(_)),
        "off everywhere"
    );
    let suspicious = |r: &str| row(&format!("linter.rules.suspicious.{r}"), None);
    assert!(matches!(suspicious("noImportCycles"), Outcome::AlreadySo(_)));
    assert!(matches!(suspicious("noConsoleLog"), Outcome::NotCarried(w) if w.contains("no stable rule of this name")));
}

#[test]
fn an_override_that_leaves_files_out_or_is_undone_gives_no_exemption() {
    let off = r#""linter": {"rules": {"suspicious": {"noExplicitAny": "off"}}}"#;
    let on = r#"{"includes": ["a/**"], "linter": {"rules": {"suspicious": {"noExplicitAny": "error"}}}}"#;
    let biome = |over: &str| format!("{{\"overrides\": [{over}]}}");
    let configs = [
        ("biome.json", biome(&format!("{{\"includes\": [\"**/*.ts\", \"!**/gen/**\"], {off}}}"))),
        ("biome.json", biome(&format!("{{\"include\": [\"**/*.ts\"], \"ignore\": [\"gen/**\"], {off}}}"))),
        ("biome.json", biome(&format!("{{\"includes\": [\"**/*.ts\"], {off}}}, {on}"))),
        ("ty.toml", "[[overrides]]\ninclude = [\"lib/**\"]\nexclude = [\"lib/old/**\"]\nrules = { invalid-assignment = \"ignore\" }\n".into()),
        ("ty.toml", "[[overrides]]\ninclude = [\"lib/**\"]\nrules = { invalid-assignment = \"ignore\" }\n[[overrides]]\ninclude = [\"lib/new/**\"]\nrules = { all = \"error\" }\n".into()),
        ("ruff.toml", "[lint.per-file-ignores]\n\"!lib/*.py\" = [\"F401\"]\n".into()),
    ];
    for (name, text) in &configs {
        let plan = planned("subtracts", &[(name, text), ("a.ts", ""), ("a.py", "")]);
        assert_eq!(plan.exemptions, [], "{text}");
    }
}
