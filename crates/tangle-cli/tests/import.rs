//! `tangle import`: settings go into `tangle.toml` and come back out of `tangle sync`, every one
//! is accounted for, and no exemption covers more than the config it came from.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REASON: &str = "tests may assert freely (.minerva/knowledge/k.md)";

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("import-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files.iter().chain(&[(".minerva/knowledge/k.md", "# k\n")]) {
        write(&dir, path, text);
    }
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(git.success());
    dir
}

fn write(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap_or_default()
}

fn tangle(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Runs an import that must work; returns its report.
fn import(dir: &Path, args: &[&str]) -> String {
    let out = tangle(dir, &[&["import"], args].concat());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

const RUFF: &str = "line-length = 100\n[lint]\nignore = [\"D203\", \"E501\"]\n[lint.per-file-ignores]\n\
\"tests/*\" = [\"S101\", \"COM812\", \"D\"]\n[lint.isort]\nknown-first-party = [\"app\"]\n\
[format]\nquote-style = \"single\"\n";
const BIOME: &str = r#"{ // the web app
  "formatter": { "indentStyle": "space", "lineWidth": 120 },
  "javascript": { "formatter": { "semicolons": "asNeeded" } },
  "overrides": [
    { "includes": ["**/*.test.ts"], "linter": { "rules": { "suspicious": { "noExplicitAny": "off" } } } },
  ],
}
"#;
const FILES: &[(&str, &str)] = &[
    ("ruff.toml", RUFF),
    ("biome.json", BIOME),
    (".rustfmt.toml", "max_width = 110\nedition = \"2021\"\n"),
    (
        "clippy.toml",
        "disallowed-names = [\"tmp\"]\ntoo-many-lines-threshold = 400\n",
    ),
    (
        "Cargo.toml",
        "[package]\nname = \"d\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    ),
    ("src/main.rs", "fn main() {}\n"),
    ("app/a.py", "x = 1\n"),
    ("tests/test_a.py", "assert True\n"),
    ("web/a.test.ts", "export const a = 1;\n"),
];

#[test]
fn settings_go_in_and_sync_writes_them_back_out() {
    let dir = project("round-trip", FILES);
    let report = import(&dir, &[]);
    assert!(
        report.contains("wrote 8 settings and 0 exemptions to tangle.toml"),
        "{report}"
    );
    for old in ["ruff.toml", "biome.json", ".rustfmt.toml", "clippy.toml"] {
        assert!(report.contains(old), "{report}");
        std::fs::remove_file(dir.join(old)).unwrap();
    }
    assert_eq!(tangle(&dir, &["sync"]).status.code(), Some(0));
    let ruff: String = read(&dir, "ruff.toml");
    for line in [
        "line-length = 100",
        "quote-style = \"single\"",
        "known-first-party = [\"app\"]",
    ] {
        assert!(ruff.contains(line), "{ruff}");
    }
    let text = read(&dir, "biome.jsonc");
    let biome: serde_json::Value = serde_json::from_str(text.split_once('\n').unwrap().1).unwrap();
    assert_eq!(biome["formatter"]["indentStyle"], "space");
    assert_eq!(biome["formatter"]["lineWidth"], 120);
    assert_eq!(biome["javascript"]["formatter"]["semicolons"], "asNeeded");
    assert!(read(&dir, "rustfmt.toml").contains("max_width = 110"));
    let clippy = read(&dir, "clippy.toml");
    assert!(
        clippy.contains("disallowed-names = [\"tmp\"]") && !clippy.contains("400"),
        "{clippy}"
    );
    // The synced files are not configs to import again.
    assert!(import(&dir, &[]).contains("found no linter or formatter config"));
}

#[test]
fn a_rule_off_needs_a_reason_that_cites_a_record() {
    let dir = project("reason", FILES);
    let report = import(&dir, &["--dry-run"]);
    assert!(
        report.contains("needs a reason  lint.per-file-ignores.tests/*: S101"),
        "{report}"
    );
    assert!(
        report.contains("biome/lint/suspicious/noExplicitAny in **/*.test.ts"),
        "{report}"
    );
    assert!(!dir.join("tangle.toml").exists(), "a dry run writes nothing");
    let refused = tangle(&dir, &["import", "--reason", "because we said so"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("cites no record"));
    assert!(!dir.join("tangle.toml").exists(), "nothing is written for a bad reason");
    import(&dir, &["--reason", REASON]);
    let toml = read(&dir, "tangle.toml");
    let exempted = |rule: &str, path: &str| toml.contains(&format!("rule = \"{rule}\"\npath = \"{path}\""));
    assert!(exempted("ruff/S101", "tests/*"), "{toml}");
    assert!(
        exempted("biome/lint/suspicious/noExplicitAny", "**/*.test.ts"),
        "{toml}"
    );
    // Not a rule tangle leaves off, a group of rules, or one ignored everywhere.
    assert_eq!(toml.matches("[[exemptions]]").count(), 2, "{toml}");
    // Both survive the way back out, as each tool's own ignores.
    for old in ["ruff.toml", "biome.json", ".rustfmt.toml", "clippy.toml"] {
        std::fs::remove_file(dir.join(old)).unwrap();
    }
    assert_eq!(tangle(&dir, &["sync"]).status.code(), Some(0));
    let ruff: toml_edit::DocumentMut = read(&dir, "ruff.toml").parse().unwrap();
    let ignores = ruff["lint"]["per-file-ignores"].to_string();
    assert!(ignores.contains("S101"), "{ruff}");
    let text = read(&dir, "biome.jsonc");
    let biome: serde_json::Value = serde_json::from_str(text.split_once('\n').unwrap().1).unwrap();
    assert!(biome["overrides"].to_string().contains("noExplicitAny"), "{biome}");
}

#[test]
fn a_second_import_changes_nothing_and_what_is_written_stands() {
    let mine = "# ours\nexclude = [\"gen/**\"] # generated\n\n[external.ruff]\nformat = { line-length = 90 }\n\n\
[[exemptions]]\nrule = \"ruff/S101\"\npath = \"tests/*\"\nreason = \"tests assert things (.minerva/knowledge/k.md)\"\n";
    let dir = project("again", &[FILES, &[("tangle.toml", mine)]].concat());
    let report = import(&dir, &["--reason", REASON]);
    assert!(report.contains("tangle.toml says 90, this says 100"), "{report}");
    let once = read(&dir, "tangle.toml");
    assert!(
        once.starts_with("# ours\nexclude = [\"gen/**\"] # generated\n"),
        "{once}"
    );
    assert!(
        once.contains("format = { line-length = 90, quote-style = \"single\" }"),
        "{once}"
    );
    assert_eq!(once.matches("ruff/S101").count(), 1, "{once}");
    let report = import(&dir, &["--reason", REASON]);
    assert!(report.contains("nothing new for tangle.toml"), "{report}");
    assert_eq!(read(&dir, "tangle.toml"), once);
}

#[test]
fn a_default_export_off_where_the_framework_loads_the_file_is_already_so() {
    let off = |glob: &str| {
        format!(r#"{{"includes": ["{glob}"], "linter": {{"rules": {{"style": {{"noDefaultExport": "off"}}}}}}}}"#)
    };
    let biome = format!(
        r#"{{"overrides": [{}, {}, {}, {}]}}"#,
        off("mobile/src/app/**"),
        off("mobile/src/lib/**"),
        off("web/app/pages/**"),
        off("nx/modules/**")
    );
    let files = [
        ("package.json", r#"{"name": "root", "private": true}"#),
        ("biome.json", biome.as_str()),
        (
            "mobile/package.json",
            r#"{"name": "app", "dependencies": {"expo-router": "1"}}"#,
        ),
        ("mobile/src/app/_layout.tsx", "export default function L() {}\n"),
        // Biome does not lint a stylesheet, so it neither needs the exemption nor blocks "already so".
        ("mobile/src/app/global.css", "body {}\n"),
        ("mobile/src/lib/x.ts", "export default 1;\n"),
        (
            "web/package.json",
            r#"{"name": "web", "dependencies": {"@react-router/dev": "7"}}"#,
        ),
        ("web/app/routes.ts", "export default [index(\"./pages/home.tsx\")];\n"),
        ("web/app/pages/home.tsx", "export default function H() {}\n"),
        // Nuxt loads nx/modules/, but not the nested package's own src/.
        ("nx/package.json", r#"{"name": "nx", "dependencies": {"nuxt": "3"}}"#),
        ("nx/modules/bar/x.ts", "export default 1;\n"),
        ("nx/modules/foo/package.json", r#"{"name": "foo"}"#),
        ("nx/modules/foo/src/t.ts", "export default 1;\n"),
    ];
    let dir = project("framework-default-export", &files);
    import(&dir, &["--reason", REASON]);
    let toml = read(&dir, "tangle.toml");
    // Expo Router loads every file under mobile/src/app/, where tangle already has the rule off. The
    // page only routes.ts names keeps the rule, and so does the package nested in nx/modules/, so
    // their exemptions are written.
    assert_eq!(toml.matches("[[exemptions]]").count(), 3, "{toml}");
    assert!(toml.contains("path = \"mobile/src/lib/**\""), "{toml}");
    assert!(toml.contains("path = \"web/app/pages/**\""), "{toml}");
    assert!(toml.contains("path = \"nx/modules/**\""), "{toml}");
}
