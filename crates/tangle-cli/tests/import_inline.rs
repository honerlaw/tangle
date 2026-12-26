//! `tangle import` into a `tangle.toml` written with inline tables: every comment stays with its
//! key, and a table on one line stays on it.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("inline-{name}"));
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

const BIOME: &str = r#"{
  "formatter": { "indentWidth": 3, "lineWidth": 110 },
  "linter": { "rules": { "style": { "noRestrictedGlobals": {
    "level": "error", "options": { "deniedGlobals": { "event": "no" } } } } } }
}"#;

/// `tangle.toml` after importing two style keys and a rule option into `mine`.
fn after(name: &str, mine: &str) -> String {
    let files = [
        ("biome.json", BIOME),
        ("tangle.toml", mine),
        ("a.ts", "export const a = 1;\n"),
    ];
    let dir = project(name, &files);
    import(&dir, &[]);
    let after = read(&dir, "tangle.toml");
    assert!(import(&dir, &[]).contains("nothing new"), "{after}");
    let doc: toml_edit::DocumentMut = after.parse().unwrap();
    let biome = &doc["external"]["biome"];
    assert_eq!(biome["format"]["indent-width"].as_integer(), Some(3), "{after}");
    assert_eq!(biome["format"]["line-width"].as_integer(), Some(110), "{after}");
    let options = &biome["rule-options"]["noRestrictedGlobals"]["deniedGlobals"];
    assert_eq!(options["event"].as_str(), Some("no"), "{after}");
    after
}

#[test]
fn a_table_on_one_line_stays_on_it() {
    let shapes = [
        "[external.biome]\nformat = { semicolons = \"always\" } # house style\n",
        "[external.biome]\nformat = { semicolons = \"always\", }\n",
        "[external]\nbiome = { format = { semicolons = \"always\" } } # all\n",
        "[external]\nbiome = { format = { semicolons = \"always\" }, }\n",
        "[external]\nbiome = { format.semicolons = \"always\" }\n",
        "external = { biome = { format = { semicolons = \"always\" } } }\n",
        "external = {}\n",
    ];
    for (n, mine) in shapes.iter().enumerate() {
        let after = after(&format!("one-{n}"), mine);
        let written = after.lines().find(|l| l.contains("indent-width")).unwrap();
        let line = mine.lines().last().unwrap();
        assert!(written.starts_with(line.split(" =").next().unwrap()), "{after}");
        assert!(written.contains("line-width"), "{after}");
        if let Some((_, comment)) = line.split_once('#') {
            assert!(written.ends_with(comment), "{after}");
        }
        assert!(!after.contains("  ,") && !after.contains(" ,"), "{after}");
    }
}

#[test]
fn a_comment_stays_with_its_key() {
    let shapes = [
        "[external.biome]\nformat = { # style\n  # agreed\n  semicolons = \"always\", # house\n}\n",
        "[external.biome]\nformat = {\n  semicolons = \"always\" # house\n}\n",
        "[external.biome]\nformat = {\n  semicolons = \"always\"\n}\n",
        "[external]\nbiome = {\n  format = { semicolons = \"always\" }, # house\n}\n",
        "[external]\nbiome = {\n  format.semicolons = \"always\", # house\n}\n",
        "external = {\n  biome = { format = { semicolons = \"always\" } }, # house\n}\n",
    ];
    for (n, mine) in shapes.iter().enumerate() {
        let after = after(&format!("many-{n}"), mine);
        for line in mine.lines().filter(|l| l.contains('#')) {
            let (key, comment) = line.split_once('#').unwrap();
            let kept = after
                .lines()
                .find(|l| l.ends_with(comment))
                .unwrap_or_else(|| panic!("{after}"));
            let first = key.trim_end().trim_end_matches([',', '}', ' ']);
            assert!(kept.starts_with(first), "{after}");
        }
    }
}
