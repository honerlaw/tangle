//! `import::plan` on formatter values: out of range, mistyped, hidden, or spelled differently.

use std::path::{Path, PathBuf};
use tangle_core::Config;
use tangle_external::import::{Outcome, Plan, plan};

/// The plan for a repository of these files, as though a reason to cite was given.
fn planned(name: &str, files: &[(&str, &str)]) -> Plan {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("values-{name}"));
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

/// The outcomes of one setting of one file.
fn outcomes(plan: &Plan, source: &str, key: &str) -> Vec<Outcome> {
    let of = plan
        .rows
        .iter()
        .filter(|r| r.source == Path::new(source) && r.key.join(".") == key);
    of.map(|r| r.outcome.clone()).collect()
}

#[test]
fn a_refused_value_still_hides_the_one_beneath_it() {
    let files = [
        (".prettierrc", "printWidth: 400\n"),
        (".editorconfig", "[*]\nmax_line_length = 100\n"),
        ("a.ts", ""),
    ];
    assert_eq!(
        fact(&planned("hides", &files), "format.line-width"),
        None,
        "no config in use says 100"
    );
}

#[test]
fn a_value_the_formatter_refuses_is_not_carried() {
    let options = r#"{"printWidth": 400, "tabWidth": "2", "bracketSpacing": 1, "semi": false}"#;
    let nulled = r#"{"linter": {"rules": {"style": {"noRestrictedImports": {"level": "error", "options": {"paths": {"lodash": null}}}}}},
        "formatter": {"enabled": false}}"#;
    let files = [
        (".prettierrc", options),
        ("biome.json", nulled),
        ("ruff.toml", "line-length = \"100\"\nindent-width = 0\n"),
        ("a.ts", ""),
        ("a.py", ""),
    ];
    let plan = planned("values", &files);
    for (source, key) in [
        (".prettierrc", "printWidth"),
        (".prettierrc", "tabWidth"),
        (".prettierrc", "bracketSpacing"),
        ("ruff.toml", "line-length"),
        ("ruff.toml", "indent-width"),
    ] {
        let found = outcomes(&plan, source, key);
        assert!(
            matches!(found.as_slice(), [Outcome::NotCarried(why)] if why.contains("takes")),
            "{key}: {found:?}"
        );
    }
    let mut at: Vec<_> = plan.facts.iter().map(|f| f.at.join(".")).collect();
    at.sort();
    assert_eq!(at, ["format.indent-style", "format.semicolons"]);
}

#[test]
fn a_tab_is_as_wide_as_tab_width_says() {
    let width = |style: &str| {
        let text = format!("[*]\nindent_style = {style}\nindent_size = 2\ntab_width = 8\n");
        let files = [(".editorconfig", text.as_str()), (".prettierrc", "{}"), ("a.ts", "")];
        let plan = planned("tabs", &files);
        assert_eq!(
            plan.rows
                .iter()
                .filter(|r| r.source == Path::new(".editorconfig"))
                .count(),
            3
        );
        fact(&plan, "format.indent-width").unwrap()
    };
    assert_eq!([width("tab"), width("space")], ["8", "2"]);
}

#[test]
fn the_roots_prettier_decides_its_defaults() {
    let files = [
        (
            "apps/old/package.json",
            r#"{"devDependencies": {"prettier": "^2.1.0"}}"#,
        ),
        ("package.json", r#"{"devDependencies": {"prettier": "^3.1.0"}}"#),
        ("a.ts", ""),
    ];
    assert_eq!(fact(&planned("versions", &files), "format.trailing-commas"), None);
}

#[test]
fn small_spellings_carry() {
    let files = [
        ("biome.json", r#"{"formatter": {"bracketSameLine": true}}"#),
        ("pyproject.toml", "[tool.isort]\nknown_first_party = \"a, b\"\n"),
        ("a.ts", ""),
        ("a.py", ""),
    ];
    let plan = planned("small", &files);
    assert_eq!(fact(&plan, "format.bracket-same-line").as_deref(), Some("true"));
    assert_eq!(
        fact(&plan, "rule-options.isort.known-first-party").as_deref(),
        Some("[\"a\",\"b\"]")
    );
}

#[test]
fn ruffs_src_is_already_so_only_where_tangle_looks() {
    let of = |src: &str| {
        let ruff = format!("src = [{src}]\n");
        let files = [
            ("ruff.toml", ruff.as_str()),
            ("api/pyproject.toml", "[project]\nname = \"a\"\n"),
            ("a.py", ""),
        ];
        outcomes(&planned("src", &files), "ruff.toml", "src").remove(0)
    };
    assert!(matches!(of(r#"".", "src", "api", "api/src""#), Outcome::AlreadySo(_)));
    assert!(matches!(of(r#""src", "lib""#), Outcome::NotCarried(_)));
}
