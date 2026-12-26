//! What `tangle check` says after an import: Prettier's formatting still passes, and synced
//! configs may be git-ignored.
//!
//! The runs fetch the real tools, so they need `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// `(rule, file)` of every finding `check --only` reports.
fn check(dir: &Path, only: &str) -> Vec<(String, String)> {
    let out = tangle(dir, &["check", "--no-baseline", "--only", only, "--format", "json"]);
    let report: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    let findings = report["findings"].as_array().unwrap();
    findings
        .iter()
        .map(|f| (text(&f["rule_id"]), text(&f["location"]["file"])))
        .collect()
}

fn fetches() -> bool {
    let on = std::env::var_os("TANGLE_FETCH_TESTS").is_some();
    if !on {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff, ty and Biome and run them");
    }
    on
}

#[test]
fn a_git_ignored_synced_config_is_judged_only_when_it_is_stale() {
    if !fetches() {
        return;
    }
    let files = [
        ("a.py", "\"\"\"A.\"\"\"\n"),
        ("tangle.toml", "[external.ruff]\nformat = { line-length = 100 }\n"),
        (".gitignore", "/ruff.toml\n/ty.toml\n"),
    ];
    let dir = project("ignored", &files);
    assert_eq!(
        check(&dir, "external-config"),
        [],
        "a missing synced file is no finding"
    );
    assert_eq!(tangle(&dir, &["sync"]).status.code(), Some(0));
    assert_eq!(check(&dir, "external-config"), []);
    write(&dir, "tangle.toml", "[external.ruff]\nformat = { line-length = 90 }\n");
    assert_eq!(
        check(&dir, "external-config"),
        [("external-config".into(), "ruff.toml".into())]
    );
    let text = tangle(&dir, &["check", "--only", "external-config"]).stdout;
    assert!(String::from_utf8_lossy(&text).contains("run `tangle sync`"));
}

#[test]
fn an_imported_exemption_is_cited_and_exempts() {
    if !fetches() {
        return;
    }
    let files = [
        ("ruff.toml", "[lint.per-file-ignores]\n\"tests/*\" = [\"S101\"]\n"),
        ("tests/test_a.py", "assert True\n"),
    ];
    let dir = project("cited", &files);
    let has = |found: &[(String, String)], rule: &str| found.iter().any(|(r, _)| r == rule);
    assert!(has(&check(&dir, "ruff/"), "ruff/S101"));
    import(&dir, &["--reason", "tests may assert freely (.minerva/knowledge/k.md)"]);
    std::fs::remove_file(dir.join("ruff.toml")).unwrap();
    assert!(!has(&check(&dir, "ruff/"), "ruff/S101"));
    assert_eq!(check(&dir, "suppression-uncited"), []);
    assert_eq!(check(&dir, "suppression-unused"), []);
}

/// What Prettier itself wrote for one source, under each config.
const PRETTIER_3: &str = r#"import {alpha, beta} from './x'
export const config = {a: 1, 'b-c': "it's", nested: {list: [1, 2, 3], text: 'say "hi"'}}
export function wide(
    firstArgument: string,
    secondArgument: number,
    thirdArgument: boolean,
): string {
    return firstArgument + secondArgument + thirdArgument
}
export const f = (x: number) => x * 2
if (config.a) {
    console.log(alpha, beta, `t ${f(2)}`)
}
export const call = wide(
    'a long string argument here',
    12345,
    config.a === 1 && f(3) > 4 && f(5) < 100,
)
"#;
const PRETTIER_2: &str = r#"import { alpha, beta } from "./x";
export const config = {
  a: 1,
  "b-c": "it's",
  nested: { list: [1, 2, 3], text: 'say "hi"' },
};
export function wide(
  firstArgument: string,
  secondArgument: number,
  thirdArgument: boolean
): string {
  return firstArgument + secondArgument + thirdArgument;
}
export const f = (x: number) => x * 2;
if (config.a) {
  console.log(alpha, beta, `t ${f(2)}`);
}
export const call = wide(
  "a long string argument here",
  12345,
  config.a === 1 && f(3) > 4 && f(5) < 100
);
"#;

#[test]
fn what_prettier_formatted_stays_formatted() {
    if !fetches() {
        return;
    }
    let options =
        "printWidth: 100\ntabWidth: 4\nsemi: false\nsingleQuote: true\narrowParens: avoid\nbracketSpacing: false\n";
    let three = [("a.ts", PRETTIER_3), (".prettierrc", options)];
    // No config at all: Prettier 2's own defaults, with the width from `.editorconfig`.
    let two = [
        ("a.ts", PRETTIER_2),
        ("package.json", "{\"devDependencies\": {\"prettier\": \"^2.8.0\"}}\n"),
        (
            ".editorconfig",
            "root = true\n[*]\nmax_line_length = 80\nindent_size = 2\n[*.md]\nmax_line_length = 40\n",
        ),
    ];
    for (name, files) in [("prettier-3", &three[..]), ("prettier-2", &two[..])] {
        let dir = project(name, files);
        let before = check(&dir, "biome/");
        assert!(
            before.iter().any(|(r, _)| r == "biome/format"),
            "Biome's own style differs: {before:?}"
        );
        import(&dir, &[]);
        let after = check(&dir, "biome/");
        let toml = read(&dir, "tangle.toml");
        assert!(!after.iter().any(|(r, _)| r == "biome/format"), "{after:?}\n{toml}");
    }
}
