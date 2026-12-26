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
fn eslint_errors_and_warnings_fail_unless_a_root_lets_warnings_pass() {
    let dir = project("ext-eslint", "[external.eslint]\n", "9.39.4");
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "clean: {text}");

    write(&dir, &[("src/a.js", "export const a = 1;\ndebugger;\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "a warning is a finding: {text}");
    assert!(text.contains("eslint/no-debugger"), "{text}");

    write(&dir, &[("src/a.js", "export const a = 1;\nconsole.log(a);\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("eslint/no-console") && text.contains("src/a.js:2"),
        "{text}"
    );

    let dir = project(
        "ext-eslint-warnings",
        "[external.eslint]\nroots = [{ dir = \".\", paths = [\"src\"], warnings = false }]\n",
        "9.39.4",
    );
    write(&dir, &[("src/a.js", "export const a = 1;\ndebugger;\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "`warnings = false` lets a warning pass: {text}");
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

/// A project whose `package.json` declares `eslint`, with a config: no section is needed.
fn detected(name: &str) -> PathBuf {
    let dir = project(name, "", "9.39.4");
    write(
        &dir,
        &[
            ("eslint.config.js", "export default [];\n"),
            (
                "package.json",
                r#"{"name": "p", "devDependencies": {"eslint": "9.39.4"}}"#,
            ),
            ("src/a.js", "console.log(1);\n"),
        ],
    );
    dir
}

#[test]
fn eslint_is_detected_from_a_config_and_a_declared_dependency() {
    let dir = detected("ext-eslint-detected");
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("eslint/no-console"), "{text}");

    // It runs, so its own suppressions must cite a record.
    write(
        &dir,
        &[(
            "src/a.js",
            "// eslint-disable-next-line no-alert\nexport const a = 1;\n",
        )],
    );
    let (code, text) = check(&dir);
    assert!(code == Some(1) && text.contains("suppression-uncited"), "{text}");

    // Neither half alone, nor a config with nothing beside it to lint.
    for (name, file) in [
        ("no-config", "eslint.config.js"),
        ("undeclared", "package.json"),
        ("no-source", "src/a.js"),
    ] {
        let dir = detected(&format!("ext-eslint-{name}"));
        std::fs::remove_file(dir.join(file)).unwrap();
        let (_, text) = check(&dir);
        assert!(!text.contains("eslint/"), "{name}: {text}");
    }
}

#[test]
fn a_nested_eslint_config_is_a_root_the_outer_one_leaves_out() {
    let dir = detected("ext-eslint-nested");
    write(
        &dir,
        &[
            ("web/eslint.config.js", "export default [];\n"),
            ("web/src/b.js", "console.log(2);\n"),
            // Record what each run is told, beside the report.
            ("args.log", ""),
        ],
    );
    let bin = dir.join("node_modules/.bin/eslint");
    let log = dir.join("args.log");
    let fake = FAKE_ESLINT.replacen(
        "set -e\n",
        &format!("set -e\necho \"$PWD $*\" >> '{}'\n", log.display()),
        1,
    );
    std::fs::write(&bin, fake).unwrap();
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("src/a.js:1") && text.contains("web/src/b.js:1"), "{text}");
    let runs = std::fs::read_to_string(&log).unwrap();
    assert_eq!(runs.lines().count(), 2, "{runs}");
    let outer: Vec<&str> = runs.lines().filter(|l| l.contains("--ignore-pattern=web/")).collect();
    assert!(outer.len() == 1 && !outer[0].contains("/web "), "{runs}");
}

#[test]
fn a_detected_eslint_that_cannot_lint_is_a_finding_and_one_not_installed_ends_the_run() {
    let dir = detected("ext-eslint-broken");
    let bin = dir.join("node_modules/.bin/eslint");
    std::fs::write(&bin, "#!/bin/sh\necho 'Oops! cannot load the config' >&2\nexit 2\n").unwrap();
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("eslint/not-evaluated") && text.contains("eslint.config.js"),
        "{text}"
    );
    // With a section, the repository asked for it: a run error, as before.
    write(&dir, &[("tangle.toml", "[external.eslint]\n")]);
    assert_eq!(check(&dir).0, Some(2));

    write(&dir, &[("tangle.toml", "")]);
    std::fs::write(&bin, "#!/bin/sh\nprintf '[]'\n").unwrap();
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("eslint/not-evaluated") && text.contains("linted no files"),
        "{text}"
    );

    std::fs::remove_dir_all(dir.join("node_modules")).unwrap();
    let (code, text) = check(&dir);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("npm ci"), "{text}");
}
