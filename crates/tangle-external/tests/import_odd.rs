//! `import::plan` on configs that are unusual but real.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("odd-{name}"));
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

#[test]
fn every_file_is_everywhere_however_it_is_spelled() {
    let ruff = [
        "**",
        "*",
        "**/*",
        "**/**",
        "**/**/*",
        "{**/*}",
        "**/*.*",
        "*.py",
        "**/*.{py,pyi}",
    ];
    for pattern in ruff {
        let text =
            format!("[lint.per-file-ignores]\n\"{pattern}\" = [\"S101\"]\n[format]\nexclude = [\"{pattern}\"]\n");
        assert_eq!(
            exempted(&planned("all", &[("ruff.toml", &text), ("a.py", "")])),
            [""; 0],
            "{pattern}"
        );
    }
    let each = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]
        .map(|e| format!("\"**/*.{e}\""))
        .join(", ");
    for patterns in [
        "\"**/**\"",
        "\"**/**/*\"",
        "\"**/*.{js,jsx,mjs,cjs,ts,tsx,mts,cts}\"",
        &each,
    ] {
        let rules = r#""linter": {"rules": {"suspicious": {"noExplicitAny": "off"}}}"#;
        let text = format!(
            "{{\"overrides\": [{{\"includes\": [{patterns}], \"formatter\": {{\"enabled\": false}}, {rules}}}]}}"
        );
        assert_eq!(
            exempted(&planned("all", &[("biome.json", &text), ("a.ts", "")])),
            [""; 0],
            "{patterns}"
        );
    }
    let text = "[[overrides]]\ninclude = [\"**/**\"]\nrules = { invalid-assignment = \"ignore\" }\n";
    assert_eq!(exempted(&planned("all", &[("ty.toml", text), ("a.py", "")])), [""; 0]);
}

#[test]
fn overrides_that_cover_every_file_between_them_are_everywhere() {
    let off = r#""linter": {"rules": {"suspicious": {"noExplicitAny": "off"}}}"#;
    let over = |glob: &str| format!("{{\"includes\": [\"{glob}\"], {off}}}");
    let text = |a: &str, b: &str| format!("{{\"overrides\": [{}, {}]}}", over(a), over(b));
    let of = |a, b| {
        exempted(&planned(
            "between",
            &[("web/biome.json", &text(a, b)), ("web/a.ts", "")],
        ))
    };
    assert_eq!(of("**/*.{ts,tsx,mts,cts}", "**/*.{js,jsx,mjs,cjs}"), [""; 0]);
    assert_eq!(of("**/*.ts", "**/*.js").len(), 2);
}

#[test]
fn an_unreadable_nested_config_still_stops_a_pattern() {
    let root =
        r#"{"overrides": [{"includes": ["src/**"], "linter": {"rules": {"suspicious": {"noDebugger": "off"}}}}]}"#;
    let files = |nested| {
        [
            ("biome.json", root),
            ("src/pkg/biome.json", nested),
            ("src/pkg/a.ts", ""),
        ]
    };
    assert_eq!(exempted(&planned("broken", &files("{ nonsense"))), [""; 0]);
    let plan = planned(
        "mark",
        &files("\u{feff}{\"root\": false, \"formatter\": {\"lineWidth\": 90}}"),
    );
    assert_eq!(exempted(&plan), [""; 0]);
    assert_eq!(
        fact(&plan, "format.line-width").as_deref(),
        Some("90"),
        "a byte order mark hides nothing"
    );
}

#[test]
fn ruffs_lint_table_wins_over_the_top_level() {
    let text = "[per-file-ignores]\n\"a.py\" = [\"F401\"]\n[isort]\nknown-first-party = [\"top\"]\n\
[lint.per-file-ignores]\n\"b.py\" = [\"F401\"]\n[lint.isort]\nknown-first-party = [\"inlint\"]\n";
    let plan = planned("both", &[("ruff.toml", text), ("a.py", ""), ("b.py", "")]);
    assert_eq!(exempted(&plan), ["ruff/F401 **/b.py"]);
    assert_eq!(
        fact(&plan, "rule-options.isort.known-first-party").as_deref(),
        Some("[\"inlint\"]")
    );
}

#[test]
fn a_list_with_nothing_or_no_name_in_it_has_a_row() {
    let ruff = "[lint]\nselect = []\nignore = []\nextend-ignore = [501]\n[lint.per-file-ignores]\n\"x.py\" = []\n[format]\nexclude = []\n";
    let files = [
        ("ruff.toml", ruff),
        ("biome.json", r#"{"extends": []}"#),
        ("a.py", ""),
        ("a.ts", ""),
    ];
    let plan = planned("empty", &files);
    for key in [
        "lint.select",
        "lint.ignore",
        "lint.extend-ignore",
        "lint.per-file-ignores.x.py",
        "format.exclude",
    ] {
        assert_eq!(outcomes(&plan, "ruff.toml", key).len(), 1, "{key}");
    }
    assert_eq!(outcomes(&plan, "biome.json", "extends").len(), 1);
}
