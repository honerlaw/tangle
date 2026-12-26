//! `import::plan` where configs extend one another, whatever the base's file is called.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bases-{name}"));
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

const OFF: &str =
    r#""overrides": [{"includes": ["**/*.test.ts"], "linter": {"rules": {"suspicious": {"noExplicitAny": "off"}}}}]"#;

#[test]
fn a_manifest_base_is_only_its_ruff_table() {
    let manifest = "[project]\nname = \"a\"\nversion = \"1\"\n[tool.ruff]\nline-length = 120\n[tool.ruff.lint.per-file-ignores]\n\"tests/*\" = [\"S101\"]\n";
    let child = "extend = \"../pyproject.toml\"\nindent-width = 2\n";
    let files = [
        ("pyproject.toml", manifest),
        ("pkg/ruff.toml", child),
        ("a.py", ""),
        ("pkg/a.py", ""),
    ];
    let plan = planned("manifest", &files);
    let length = outcomes(&plan, "pyproject.toml", "tool.ruff.line-length");
    assert!(matches!(length.as_slice(), [Outcome::Imported(_)]), "{length:?}");
    assert!(
        plan.rows.iter().all(|r| r.key.first().is_none_or(|k| k != "project")),
        "{:#?}",
        plan.rows
    );
    let read: Vec<_> = plan
        .read
        .iter()
        .map(|r| (r.source.to_str().unwrap(), r.table.as_str()))
        .collect();
    assert_eq!(read, [("pyproject.toml", "tool.ruff"), ("pkg/ruff.toml", "")]);
    // Shadowed by a `ruff.toml` that extends it, the table is still that config's base.
    let files = [
        ("pyproject.toml", manifest),
        ("ruff.toml", "extend = \"pyproject.toml\"\n"),
        ("a.py", ""),
    ];
    let plan = planned("shadowed", &files);
    assert_eq!(fact(&plan, "format.line-length").as_deref(), Some("120"));
    assert_eq!(exempted(&plan), [""; 0]);
}

#[test]
fn a_base_named_like_a_config_is_a_base_where_it_governs_nothing() {
    let base = "line-length = 120\n[lint.per-file-ignores]\n\"tests/*\" = [\"S101\"]\n";
    let child = "extend = \"../base/ruff.toml\"\nline-length = 100\n";
    let files = [("base/ruff.toml", base), ("zeta/ruff.toml", child), ("zeta/a.py", "")];
    let plan = planned("ruff", &files);
    assert_eq!(fact(&plan, "format.line-length").as_deref(), Some("100"));
    assert_eq!(exempted(&plan), [""; 0]);
    let shared = format!("{{\"formatter\": {{\"lineWidth\": 120, \"indentWidth\": 3}}, {OFF}}}");
    let web = r#"{"extends": ["../config/biome.json"], "formatter": {"lineWidth": 100}}"#;
    let files = [
        ("config/biome.json", shared.as_str()),
        ("web/biome.json", web),
        ("web/a.ts", ""),
    ];
    let plan = planned("biome", &files);
    assert_eq!(fact(&plan, "format.line-width").as_deref(), Some("100"));
    assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("3"));
    assert_eq!(exempted(&plan), [""; 0]);
}

#[test]
fn a_config_that_governs_files_keeps_its_own_rule_offs() {
    let base = "line-length = 120\n[lint.per-file-ignores]\n\"tests/*\" = [\"S101\"]\n";
    let files = [
        ("base/ruff.toml", base),
        ("base/tests/a.py", ""),
        ("zeta/ruff.toml", "extend = \"../base/ruff.toml\"\n"),
        ("zeta/tests/a.py", ""),
    ];
    assert_eq!(exempted(&planned("both", &files)), ["ruff/S101 base/tests/*"]);
}

#[test]
fn an_inherited_value_ranks_with_the_config_that_inherits_it() {
    let files = [
        ("ruff.toml", "extend = \"config/ruff.toml\"\n"),
        ("config/ruff.toml", "line-length = 120\n"),
        ("config/a.py", ""),
        ("pyproject.toml", "[tool.black]\nline-length = 90\n"),
        ("a.py", ""),
    ];
    let plan = planned("rank", &files);
    assert_eq!(fact(&plan, "format.line-length").as_deref(), Some("120"));
    assert!(matches!(
        outcomes(&plan, "config/ruff.toml", "line-length").as_slice(),
        [Outcome::Imported(_)]
    ));
    assert!(matches!(
        outcomes(&plan, "pyproject.toml", "tool.black.line-length").as_slice(),
        [Outcome::Kept(_)]
    ));
}

#[test]
fn a_formatter_switched_off_in_a_base_is_off() {
    let off = r#"{"formatter": {"enabled": false}}"#;
    let common = [
        ("package.json", r#"{"devDependencies": {"prettier": "^3.0.0"}}"#),
        (".editorconfig", "[*]\nindent_size = 4\n"),
        ("packages/x/a.ts", ""),
        ("a.ts", ""),
    ];
    let nested = [
        ("biome.json", off),
        ("packages/x/biome.json", r#"{"root": false, "extends": "//"}"#),
    ];
    let shared = [
        ("base.json", off),
        ("packages/x/biome.json", r#"{"extends": ["../../base.json"]}"#),
        (
            "packages/y/biome.json",
            r#"{"extends": ["../../base.json"], "javascript": {"formatter": {"quoteStyle": "single"}}}"#,
        ),
        ("packages/y/a.ts", ""),
    ];
    for (name, configs) in [("root", &nested[..]), ("shared", &shared[..])] {
        let plan = planned(name, &[&common[..], configs].concat());
        assert_eq!(
            fact(&plan, "format.indent-style").as_deref(),
            Some("\"space\""),
            "{name}"
        );
        assert_eq!(fact(&plan, "format.indent-width").as_deref(), Some("4"), "{name}");
        assert_eq!(fact(&plan, "format.quote-style"), None, "{name}");
    }
}

#[test]
fn two_configs_that_extend_each_other_end() {
    let files = [
        ("a/ruff.toml", "extend = \"../b/ruff.toml\"\nline-length = 90\n"),
        ("b/ruff.toml", "extend = \"../a/ruff.toml\"\n"),
        ("a.py", ""),
    ];
    assert_eq!(
        fact(&planned("circle", &files), "format.line-length").as_deref(),
        Some("90")
    );
}
