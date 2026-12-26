//! `tangle import` where one config extends another, or a nested one takes over.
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

#[test]
fn a_base_gives_its_style_beneath_the_child_and_no_exemption() {
    let base = "line-length = 120\nindent-width = 2\n[lint.per-file-ignores]\n\"tests/*\" = [\"S101\"]\n";
    let shared = r#"{ "formatter": { "lineWidth": 90, "indentStyle": "space" },
        "overrides": [{ "includes": ["**/*.test.ts"], "linter": { "rules": { "suspicious": { "noExplicitAny": "off" } } } }] }"#;
    let files = [
        ("ruff.toml", "extend = \"config/python.toml\"\nline-length = 100\n"),
        ("config/python.toml", base),
        (
            "biome.json",
            r#"{ "extends": ["./config/web.json", "@acme/biome"], "formatter": { "lineWidth": 100 } }"#,
        ),
        ("config/web.json", shared),
        ("tests/test_a.py", "assert True\n"),
        ("a.test.ts", "export const a = 1;\n"),
    ];
    let dir = project("base", &files);
    let report = import(&dir, &["--reason", REASON]);
    let toml = read(&dir, "tangle.toml");
    for line in [
        "line-length = 100",
        "indent-width = 2",
        "line-width = 100",
        "indent-style = \"space\"",
    ] {
        assert!(toml.contains(line), "{toml}");
    }
    assert!(!toml.contains("exemptions"), "{toml}");
    assert!(report.contains("not carried     extends: @acme/biome"), "{report}");
    assert!(
        report.contains("not carried     lint.per-file-ignores.tests/*: S101"),
        "{report}"
    );
}

#[test]
fn an_exemption_stops_where_a_nested_config_starts() {
    let files = [
        (
            "ruff.toml",
            "[lint.per-file-ignores]\n\"**/tests/**\" = [\"S101\"]\n\"scripts/*\" = [\"T201\"]\n",
        ),
        (
            "pkg/ruff.toml",
            "[lint.per-file-ignores]\n\"*_pb2.py\" = [\"D101\"]\n\"gen.py\" = [\"D102\"]\n",
        ),
        ("pkg/tests/a.py", "assert True\n"),
    ];
    let dir = project("nested", &files);
    let report = import(&dir, &["--reason", REASON]);
    assert!(report.contains("it would also cover pkg/"), "{report}");
    let toml = read(&dir, "tangle.toml");
    assert!(!toml.contains("S101"), "{toml}");
    assert!(toml.contains("path = \"scripts/*\""), "{toml}");
    assert!(
        toml.contains("path = \"pkg/**/*_pb2.py\"") && toml.contains("path = \"pkg/**/gen.py\""),
        "{toml}"
    );
}
