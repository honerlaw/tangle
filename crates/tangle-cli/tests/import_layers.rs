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

#[test]
fn the_report_deletes_only_what_tangle_replaces() {
    let css = project("css", &[("biome.json", "{\"css\": {}}\n"), ("a.css", "a {}\n")]);
    let report = import(&css, &[]);
    assert!(
        report.contains("Keep biome.json: tangle does not run the tool here"),
        "{report}"
    );
    assert!(!report.contains("Delete"), "{report}");
    let files = [
        ("biome.json", "{\"extends\": [\"@acme/biome\"]}\n"),
        ("a.ts", "export const a = 1;\n"),
    ];
    let report = import(&project("package-base", &files), &[]);
    assert!(report.contains("Before deleting biome.json"), "{report}");
}

#[test]
fn tangle_toml_keeps_its_line_ends_and_comments() {
    let mine = "\u{feff}[external.ruff]\r\nformat = { line-length = 100 }\r\n";
    let files = [
        ("ruff.toml", "line-length = 100\n"),
        ("tangle.toml", mine),
        ("a.py", "\n"),
    ];
    let dir = project("crlf", &files);
    assert!(import(&dir, &[]).contains("nothing new"));
    assert_eq!(read(&dir, "tangle.toml"), mine);
    write(&dir, "ruff.toml", "indent-width = 2\n");
    import(&dir, &[]);
    let after = read(&dir, "tangle.toml");
    assert!(
        after.starts_with('\u{feff}') && after.contains("indent-width = 2"),
        "{after:?}"
    );
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count(), "{after:?}");

    let list = "exemptions = [\n  { rule = \"ruff/F401\", path = \"b.py\", reason = \"it re-exports names (.minerva/knowledge/k.md)\" }, # keep\n]\n";
    let ignores = "[lint.per-file-ignores]\n\"a.py\" = [\"F401\", \"E402\"]\n";
    let dir = project("list", &[("ruff.toml", ignores), ("tangle.toml", list), ("a.py", "\n")]);
    import(&dir, &["--reason", REASON]);
    let after = read(&dir, "tangle.toml");
    let lines: Vec<&str> = after.lines().collect();
    assert_eq!(lines.len(), 5, "{after}");
    assert!(lines[1].contains("b.py") && lines[1].ends_with("# keep"), "{after}");
    assert!(lines[2].contains("**/a.py") && lines[3].contains("**/a.py"), "{after}");
}

#[test]
fn an_inline_table_over_several_lines_keeps_its_comments() {
    let mine =
        "[external.ruff]\nformat = { # style\n  # agreed with the data team\n  quote-style = \"single\", # c2\n}\n";
    let files = [
        ("ruff.toml", "line-length = 90\nindent-width = 2\n"),
        ("tangle.toml", mine),
        ("a.py", "\n"),
    ];
    let dir = project("inline", &files);
    import(&dir, &[]);
    let after = read(&dir, "tangle.toml");
    assert!(after.starts_with(mine.strip_suffix("}\n").unwrap()), "{after}");
    assert!(
        after.ends_with("\n  indent-width = 2,\n  line-length = 90,\n}\n"),
        "{after}"
    );
    assert!(import(&dir, &[]).contains("nothing new"));
}
