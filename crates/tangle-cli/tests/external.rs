//! End to end: a native linter run from the repository's own install, against a fake ESLint
//! that reports `console.log` as an error and `debugger` as a warning, so no Node is needed.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Prints an ESLint JSON report for `src/*.js` from wherever it runs.
const FAKE_ESLINT: &str = r#"#!/bin/sh
set -e
if ! ls src/*.js >/dev/null 2>&1; then printf '[]'; exit 0; fi
awk -v cwd="$PWD" '
  BEGIN { printf "[" }
  FNR == 1 { if (nf++) printf "]},"; printf "{\"filePath\":\"%s/%s\",\"messages\":[", cwd, FILENAME; m = 0 }
  /console\.log/ { if (m++) printf ","; printf "{\"ruleId\":\"no-console\",\"severity\":2,\"message\":\"Unexpected console statement.\",\"line\":%d,\"column\":1}", FNR }
  /debugger/ { if (m++) printf ","; printf "{\"ruleId\":\"no-debugger\",\"severity\":1,\"message\":\"Unexpected debugger statement.\",\"line\":%d,\"column\":1}", FNR }
  END { if (nf) printf "]}"; printf "]" }
' src/*.js
"#;

fn project(name: &str, config: &str, locked: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    write(
        &dir,
        &[
            ("tangle.toml", config),
            // As in any npm project: installed packages are not the workspace's own files.
            (".gitignore", "node_modules/\n"),
            ("node_modules/.bin/eslint", FAKE_ESLINT),
            ("node_modules/eslint/package.json", r#"{"version": "9.39.4"}"#),
            (
                "package-lock.json",
                &format!(r#"{{"packages": {{"node_modules/eslint": {{"version": "{locked}"}}}}}}"#),
            ),
            ("src/a.js", "export const a = 1;\n"),
        ],
    );
    let bin = dir.join("node_modules/.bin/eslint");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn check(dir: &Path) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        // Only ESLint's checks: detection would also run Biome over these `.js` files.
        .args(["check", "--only", "eslint", "--no-baseline"])
        .arg(dir)
        .output()
        .unwrap();
    (
        out.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn eslint_errors_fail_and_warnings_count_only_when_asked() {
    let dir = project("ext-eslint", "[external.eslint]\n", "9.39.4");
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "clean: {text}");

    write(&dir, &[("src/a.js", "export const a = 1;\ndebugger;\n")]);
    let (code, text) = check(&dir);
    assert_eq!(
        code,
        Some(0),
        "a warning alone passes, as plain `eslint .` does: {text}"
    );

    write(&dir, &[("src/a.js", "export const a = 1;\nconsole.log(a);\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("eslint/no-console") && text.contains("src/a.js:2"),
        "{text}"
    );

    let dir = project(
        "ext-eslint-warnings",
        "[external.eslint]\nroots = [{ dir = \".\", paths = [\"src\"], warnings = true }]\n",
        "9.39.4",
    );
    write(&dir, &[("src/a.js", "export const a = 1;\ndebugger;\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "`warnings = true` is `--max-warnings 0`: {text}");
    assert!(text.contains("eslint/no-debugger"), "{text}");
}

#[test]
fn the_install_must_be_the_locked_version_and_must_lint_something() {
    let dir = project("ext-eslint-drift", "[external.eslint]\n", "9.30.0");
    let (code, text) = check(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("eslint 9.39.4 is installed but package-lock.json locks 9.30.0"),
        "{text}"
    );

    let dir = project("ext-eslint-empty", "[external.eslint]\n", "9.39.4");
    std::fs::remove_file(dir.join("src/a.js")).unwrap();
    write(&dir, &[("src/a.ts.txt", "")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(2), "a run that linted nothing is not a pass: {text}");
    assert!(text.contains("eslint linted no files"), "{text}");

    let dir = project("ext-unknown", "[external.prettier]\n", "9.39.4");
    let (code, text) = check(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("[external.prettier]: unknown tool"), "{text}");
}

#[test]
fn a_tools_own_suppression_needs_a_cited_reason() {
    let dir = project("ext-directives", "[external.eslint]\n", "9.39.4");
    write(
        &dir,
        &[
            (
                "src/a.js",
                "// eslint-disable-next-line no-console\nexport const a = 1;\n",
            ),
            (".minerva/knowledge/cli.md", "the CLI prints its report\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("suppression-uncited") && text.contains("does not say `permanent:`"),
        "{text}"
    );

    write(
        &dir,
        &[(
            "src/a.js",
            "// eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/cli.md)\nexport const a = 1;\n",
        )],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "a cited directive passes: {text}");
}
