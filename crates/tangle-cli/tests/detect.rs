//! Language detection: with no `[external]` section, tangle runs each language's linters on what
//! it finds; `enabled = false` turns one off only with a reason citing a record; a source file no
//! tool covers is an `external-coverage` finding; and `--only` without `external` (how Qlty runs
//! tangle) detects nothing.
//!
//! The Rust runs need cargo with clippy and rustfmt. The run of every language fetches Ruff, ty
//! and Biome and installs TypeScript from npm, so it needs `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    // What the tools write is not the repository's.
    write(&dir, &[(".gitignore", "target/\nnode_modules/\nCargo.lock\n")]);
    write(&dir, files);
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn cargo_has_clippy_and_fmt() -> bool {
    let ok = ["clippy", "fmt"].iter().all(|s| {
        Command::new("cargo")
            .args([s, "--version"])
            .output()
            .is_ok_and(|o| o.status.success())
    });
    if !ok {
        eprintln!("skipped: cargo clippy and cargo fmt are not installed");
    }
    ok
}

/// `(rule ids, exit code, stderr)` of a `tangle check` with `args` before the path.
fn check(dir: &Path, args: &[&str], cache: Option<&Path>) -> (Vec<(String, String)>, Option<i32>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tangle"));
    cmd.arg("check")
        .args(args)
        .args(["--no-baseline", "--format", "json"])
        .arg(dir);
    if let Some(cache) = cache {
        cmd.env("TANGLE_CACHE", cache);
    }
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    let found = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["rule_id"].as_str().unwrap().to_string(),
                f["location"]["file"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    (found, out.status.code(), stderr)
}

fn tools(found: &[(String, String)]) -> BTreeSet<String> {
    found
        .iter()
        .filter_map(|(r, _)| r.split_once('/').map(|(t, _)| t.to_string()))
        .collect()
}

const CRATE: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
    ),
    // clippy::pedantic (cast_possible_truncation) and rustfmt (the spacing).
    (
        "src/lib.rs",
        "//! Fixture.\n\n/// Narrows.\n#[must_use]\npub fn narrow(x: u32) -> u8 {\n    x   as u8\n}\n",
    ),
];

#[test]
fn every_language_found_gets_its_tools_and_only_while_its_files_are_there() {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff, ty and Biome and install TypeScript");
        return;
    }
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let dir = project("detect-every-language", CRATE);
    write(
        &dir,
        &[
            // Ruff (an unused import) and ty (a str assigned to an int).
            ("app.py", "import os\n\ncount: int = \"three\"\n"),
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            ("web/tsconfig.json", "{ \"include\": [\"a.ts\"] }\n"),
            // Biome (the debugger statement) and tsc (a string assigned to a number).
            ("web/a.ts", "export const n: number = \"one\";\ndebugger;\n"),
        ],
    );
    let out = Command::new("npm")
        .args(["install", "--no-audit", "--no-fund", "--save-dev", "typescript@5"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    let (found, code, stderr) = check(&dir, &[], None);
    assert_eq!(code, Some(1), "{found:#?}\n{stderr}");
    let ran = tools(&found);
    for tool in ["clippy", "rustfmt", "ruff", "ty", "biome", "tsc"] {
        assert!(ran.contains(tool), "{tool} did not run: {found:#?}\n{stderr}");
    }
    assert!(!found.iter().any(|(r, _)| r == "external-coverage"), "{found:#?}");

    // Without its files a language's tools do not run.
    std::fs::remove_file(dir.join("app.py")).unwrap();
    let (found, code, stderr) = check(&dir, &[], None);
    assert_eq!(code, Some(1), "{found:#?}\n{stderr}");
    let ran = tools(&found);
    assert!(!ran.contains("ruff") && !ran.contains("ty"), "{found:#?}");
    assert!(ran.contains("clippy") && ran.contains("tsc"), "{found:#?}");
}

#[test]
fn a_switch_without_a_cited_reason_turns_nothing_off() {
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let dir = project("detect-uncited-switch", CRATE);
    write(
        &dir,
        &[(
            "tangle.toml",
            "[external.clippy]\nenabled = false\nreason = \"we will get to it later on\"\n",
        )],
    );
    let (found, code, stderr) = check(&dir, &[], None);
    assert_eq!(code, Some(1), "{found:#?}\n{stderr}");
    assert!(
        found.contains(&("suppression-uncited".into(), "tangle.toml".into())),
        "{found:#?}"
    );
    assert!(tools(&found).contains("clippy"), "clippy still runs: {found:#?}");
}

#[test]
fn a_cited_switch_turns_a_tool_off_and_covers_its_files() {
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let reason = "reason = \"the generated crate is linted where it is generated (.minerva/knowledge/off.md)\"";
    let dir = project("detect-cited-switch", CRATE);
    write(
        &dir,
        &[
            (".minerva/knowledge/off.md", "# Rust is linted upstream\n"),
            (
                "tangle.toml",
                &format!(
                    "[external.clippy]\nenabled = false\n{reason}\n\n[external.rustfmt]\nenabled = false\n{reason}\n"
                ),
            ),
        ],
    );
    let (found, code, stderr) = check(&dir, &[], None);
    assert_eq!(code, Some(0), "{found:#?}\n{stderr}");
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_rust_file_outside_every_cargo_workspace_is_uncovered() {
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let dir = project("detect-uncovered", &[("loose/stray.rs", "//! Stray.\n")]);
    let nested: Vec<(String, &str)> = CRATE.iter().map(|(p, t)| (format!("app/{p}"), *t)).collect();
    let nested: Vec<(&str, &str)> = nested.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    write(&dir, &nested);
    let (found, _, stderr) = check(&dir, &[], None);
    assert!(
        found.contains(&("external-coverage".into(), "loose/stray.rs".into())),
        "{found:#?}\n{stderr}"
    );
    assert!(tools(&found).contains("clippy"), "{found:#?}");
    assert!(
        !found
            .iter()
            .any(|(r, f)| r == "external-coverage" && f == "app/src/lib.rs"),
        "{found:#?}"
    );
}

#[test]
fn only_without_external_detects_nothing() {
    // A crate whose build fails would be a run error if clippy ran; Python would be fetched.
    let dir = project("detect-only", CRATE);
    write(
        &dir,
        &[
            ("build.rs", "fn main() {\n    panic!(\"no generator\");\n}\n"),
            ("app.py", "import os\n"),
            ("loose/stray.rs", "//! Stray.\n"),
        ],
    );
    let cache = dir.join("cache");
    let (found, code, stderr) = check(&dir, &["--only", "graph,unused,shape,declarative"], Some(&cache));
    assert_ne!(code, Some(2), "{stderr}");
    assert!(
        !found.iter().any(|(r, _)| r.contains('/') || r.starts_with("external-")),
        "{found:#?}"
    );
    assert!(!cache.exists(), "nothing is fetched");
    assert!(!dir.join("target").exists(), "cargo never ran");
}

#[test]
fn every_member_of_a_workspace_that_is_also_a_package_is_linted() {
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let dir = project(
        "detect-package-workspace",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"top\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\nmembers = [\"crates/*\"]\n",
            ),
            ("src/lib.rs", "//! Top.\n"),
            (
                "crates/m/Cargo.toml",
                "[package]\nname = \"m\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "crates/m/src/lib.rs",
                "//! Member.\n\n/// Narrows.\n#[must_use]\npub fn narrow(x: u32) -> u8 {\n    x as u8\n}\n",
            ),
            // A fixture package the workspace neither lists nor excludes: cargo refuses it.
            (
                "tests/fixtures/x/Cargo.toml",
                "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("tests/fixtures/x/src/lib.rs", "//! Fixture.\n"),
        ],
    );
    let (found, code, stderr) = check(&dir, &[], None);
    assert_eq!(code, Some(1), "{found:#?}\n{stderr}");
    assert!(
        found.contains(&("clippy/cast_possible_truncation".into(), "crates/m/src/lib.rs".into())),
        "{found:#?}"
    );
}

#[test]
fn a_repository_without_an_external_section_is_judged_on_its_source_files_only() {
    if !cargo_has_clippy_and_fmt() {
        return;
    }
    let mut files = CRATE.to_vec();
    files.push(("Dockerfile", "FROM scratch\n"));
    let dir = project("detect-outside-coverage", &files);
    let (found, _, stderr) = check(&dir, &[], None);
    assert!(
        !found.iter().any(|(r, _)| r == "external-coverage"),
        "{found:#?}\n{stderr}"
    );

    // With a section, the Dockerfile needs a tool; a cited switch accounts for it.
    write(&dir, &[("tangle.toml", "[external.rustfmt.style]\nmax_width = 100\n")]);
    let (found, _, _) = check(&dir, &[], None);
    assert!(
        found.contains(&("external-coverage".into(), "Dockerfile".into())),
        "{found:#?}"
    );
    write(
        &dir,
        &[
            (".minerva/knowledge/no-docker.md", "# The image is linted upstream\n"),
            (
                "tangle.toml",
                "[external.hadolint]\nenabled = false\nreason = \"the image is linted where it is built (.minerva/knowledge/no-docker.md)\"\n",
            ),
        ],
    );
    let (found, _, stderr) = check(&dir, &[], None);
    assert!(
        !found.iter().any(|(r, _)| r == "external-coverage"),
        "{found:#?}\n{stderr}"
    );
}
