//! clippy, rustfmt and tsc run at the repository's toolchain under tangle's strict profile:
//! clippy denies `clippy::all` and `clippy::pedantic` whatever `[lints]` says, rustfmt and
//! clippy read only the config tangle writes, tsc gets every strict flag after `-p`, and a
//! repository `clippy.toml` or `rustfmt.toml` is an `external-config` finding.
//!
//! The Rust runs need cargo with clippy and rustfmt; the tsc runs install TypeScript from npm
//! (and the index-signature run fetches Biome), so they need `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A finding as (rule, file, line).
type Found = BTreeSet<(String, String, u64)>;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

fn cargo_has(subcommand: &str) -> bool {
    let ok = Command::new("cargo")
        .args([subcommand, "--version"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: cargo {subcommand} is not installed");
    }
    ok
}

fn tangle(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(dir)
        // A repository's environment must not change what clippy and rustfmt report.
        .env("RUSTFLAGS", "--cap-lints allow")
        .env("CARGO_ENCODED_RUSTFLAGS", "--cap-lints\x1fallow")
        .env("CLIPPY_CONF_DIR", "/nonexistent")
        .env("CLIPPY_ARGS", "-A__CLIPPY_HACKERY__clippy::all__CLIPPY_HACKERY__")
        .output()
        .unwrap()
}

fn check(dir: &Path, only: &str) -> (Found, Option<i32>, String) {
    let out = tangle(
        dir,
        &["check", ".", "--no-baseline", "--only", only, "--format", "json"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    let found = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["rule_id"].as_str().unwrap().to_string(),
                f["location"]["file"].as_str().unwrap().to_string(),
                f["location"]["span"]["start_line"].as_u64().unwrap(),
            )
        })
        .collect();
    (found, out.status.code(), stderr)
}

fn has(found: &Found, rule: &str, file: &str) -> bool {
    found.iter().any(|(r, f, _)| r == rule && f == file)
}

const LONG: &str =
    "    let total_of_everything = first_value_in_the_list + second_value_in_the_list + third_value + 1 + 2 + 3 + 4;";

fn rust_files(config: &str) -> Vec<(&'static str, String)> {
    vec![
        ("tangle.toml", config.to_string()),
        // `[lints]` turns every group off; tangle's flags come after it.
        (
            "Cargo.toml",
            "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n\n[lints.clippy]\nall = \"allow\"\npedantic = \"allow\"\n".into(),
        ),
        // Each would hide a finding if read.
        ("clippy.toml", "disallowed-methods = []\n".into()),
        ("rustfmt.toml", "max_width = 200\n".into()),
        (
            "src/lib.rs",
            format!(
                "//! Fixture.\n\n/// Narrows.\n#[must_use]\npub fn narrow(x: u32) -> u8 {{\n    x as u8\n}}\n\n/// Quits.\npub fn quit() {{\n    std::process::exit(1);\n}}\n\n/// Adds.\n#[must_use]\npub fn add(first_value_in_the_list: u32, second_value_in_the_list: u32, third_value: u32) -> u32 {{\n{LONG}\n    total_of_everything\n}}\n"
            ),
        ),
    ]
}

fn write_all(name: &str, files: &[(&'static str, String)]) -> PathBuf {
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    project(name, &borrowed)
}

#[test]
fn clippy_and_rustfmt_hold_the_strict_profile_whatever_the_repository_says() {
    if !cargo_has("clippy") || !cargo_has("fmt") {
        return;
    }
    let dir = write_all("native-strict", &rust_files("[external.clippy]\n[external.rustfmt]\n"));
    let (found, code, stderr) = check(&dir, "clippy,rustfmt,external-config");
    assert_eq!(code, Some(1), "{stderr}");
    // Pedantic, though `[lints.clippy]` allows it and RUSTFLAGS caps lints.
    assert!(
        has(&found, "clippy/cast_possible_truncation", "src/lib.rs"),
        "{found:#?}\n{stderr}"
    );
    // rustfmt's default width, though rustfmt.toml allows 200.
    assert!(has(&found, "rustfmt/format", "src/lib.rs"), "{found:#?}");
    // The repository's clippy.toml empties disallowed-methods, but it is not read either way.
    assert!(!has(&found, "clippy/disallowed_methods", "src/lib.rs"), "{found:#?}");
    assert!(has(&found, "external-config", "clippy.toml"), "{found:#?}");
    assert!(has(&found, "external-config", "rustfmt.toml"), "{found:#?}");
}

#[test]
fn facts_in_tangle_toml_reach_clippy_and_rustfmt() {
    if !cargo_has("clippy") || !cargo_has("fmt") {
        return;
    }
    let config = "[external.clippy.rule-options]\ndisallowed-methods = [\"std::process::exit\"]\n\n[external.rustfmt.style]\nmax_width = 120\n";
    let dir = write_all("native-facts", &rust_files(config));
    let (found, _, stderr) = check(&dir, "clippy,rustfmt");
    assert!(
        has(&found, "clippy/disallowed_methods", "src/lib.rs"),
        "{found:#?}\n{stderr}"
    );
    assert!(!has(&found, "rustfmt/format", "src/lib.rs"), "{found:#?}");
    // A threshold is not a fact.
    std::fs::write(
        dir.join("tangle.toml"),
        "[external.clippy.rule-options]\ntoo-many-arguments-threshold = 12\n",
    )
    .unwrap();
    let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "clippy"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("thresholds stay"));
}

/// What `cargo fmt --check` and `cargo clippy`, run as an editor runs them, report: no
/// tangle, the synced configs found the usual way.
fn direct(dir: &Path) -> Found {
    let mut found = Found::new();
    let fmt = Command::new("cargo")
        .args(["fmt", "--check"])
        .current_dir(dir)
        .output()
        .unwrap();
    for line in String::from_utf8_lossy(&fmt.stdout).lines() {
        if let Some(rest) = line.strip_prefix("Diff in ") {
            let (file, line) = rest.trim_end_matches(':').rsplit_once(':').unwrap();
            let file = Path::new(file)
                .strip_prefix(dir.canonicalize().unwrap())
                .unwrap_or(Path::new(file));
            found.insert((
                "rustfmt/format".into(),
                file.to_string_lossy().into(),
                line.parse().unwrap(),
            ));
        }
    }
    let clippy = Command::new("cargo")
        .args(["clippy", "--all-targets", "--message-format=json", "--quiet", "--"])
        .args(["-W", "clippy::all", "-W", "clippy::pedantic"])
        .current_dir(dir)
        .output()
        .unwrap();
    for line in String::from_utf8_lossy(&clippy.stdout).lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let m = &msg["message"];
        let (Some(code), Some(span)) = (
            m["code"]["code"].as_str(),
            m["spans"]
                .as_array()
                .and_then(|s| s.iter().find(|s| s["is_primary"] == true)),
        ) else {
            continue;
        };
        found.insert((
            format!("clippy/{}", code.trim_start_matches("clippy::")),
            span["file_name"].as_str().unwrap().into(),
            span["line_start"].as_u64().unwrap(),
        ));
    }
    found
}

#[test]
fn editors_running_the_synced_configs_see_what_check_reports() {
    if !cargo_has("clippy") || !cargo_has("fmt") {
        return;
    }
    let config = "[external.clippy.rule-options]\ndisallowed-methods = [\"std::process::exit\"]\n\n[external.rustfmt.style]\nmax_width = 90\n";
    let dir = write_all("native-sync", &rust_files(config));
    let out = tangle(&dir, &["sync", "."]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let synced = std::fs::read_to_string(dir.join("clippy.toml")).unwrap();
    assert!(synced.starts_with("# generated by `tangle sync`"), "{synced}");
    let (found, _, stderr) = check(&dir, "clippy,rustfmt,external-config");
    assert!(
        !found.iter().any(|(r, _, _)| r == "external-config"),
        "{found:#?}\n{stderr}"
    );
    assert!(has(&found, "clippy/disallowed_methods", "src/lib.rs"), "{found:#?}");
    assert_eq!(direct(&dir), found);
    assert!(tangle(&dir, &["sync", ".", "--check"]).status.success());
}

// ---- tsc ----

fn typescript(dir: &Path, version: &str) -> bool {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to install TypeScript and run tsc");
        return false;
    }
    let out = Command::new("npm")
        .args(["install", "--no-audit", "--no-fund", "--save-dev"])
        .arg(format!("typescript@{version}"))
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    true
}

#[test]
fn tsc_runs_strict_whatever_the_tsconfig_says() {
    let dir = project(
        "native-tsc",
        &[
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            (
                "tangle.toml",
                "[external.tsc]\nprojects = [\"off/tsconfig.json\", \"partial/tsconfig.json\"]\n",
            ),
            (
                "off/tsconfig.json",
                "{ \"compilerOptions\": { \"strict\": false, \"noEmit\": true }, \"include\": [\"a.ts\"] }\n",
            ),
            ("off/a.ts", "export function echo(x) {\n  return x;\n}\n"),
            (
                "partial/tsconfig.json",
                "{ \"compilerOptions\": { \"strict\": true, \"strictNullChecks\": false }, \"include\": [\"b.ts\"] }\n",
            ),
            (
                "partial/b.ts",
                "export function size(s: string | null): number {\n  return s.length;\n}\n",
            ),
        ],
    );
    if !typescript(&dir, "5") {
        return;
    }
    let (found, _, stderr) = check(&dir, "tsc");
    // noImplicitAny, though `strict` is false.
    assert!(has(&found, "tsc/TS7006", "off/a.ts"), "{found:#?}\n{stderr}");
    // strictNullChecks, though the tsconfig turns that one member off.
    assert!(has(&found, "tsc/TS18047", "partial/b.ts"), "{found:#?}\n{stderr}");
}

#[test]
fn a_typescript_too_old_for_a_strict_flag_is_a_run_error_naming_the_version() {
    let dir = project(
        "native-tsc-old",
        &[
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            ("tangle.toml", "[external.tsc]\nprojects = [\"tsconfig.json\"]\n"),
            ("tsconfig.json", "{ \"include\": [\"a.ts\"] }\n"),
            ("a.ts", "export const x = 1;\n"),
        ],
    );
    if !typescript(&dir, "5.4") {
        return;
    }
    let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "tsc"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("--strictBuiltinIteratorReturn") && stderr.contains("TypeScript 5.6 or later"),
        "{stderr}"
    );
}

/// An index-signature read, both ways tangle could reject it.
const INDEXED: &str = "[external.tsc]\nprojects = [\"tsconfig.json\"]\n[external.biome]\n";

#[test]
fn tsc_and_biome_never_both_reject_an_index_signature_read() {
    // tsc's forced --noPropertyAccessFromIndexSignature rejects `values.KEY`; Biome's
    // useLiteralKeys rejects `values["KEY"]`. One spelling must always pass both.
    let dir = project(
        "native-index-signature",
        &[
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            ("tangle.toml", INDEXED),
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"noEmit\": true }, \"include\": [\"*.ts\"] }\n",
            ),
            (
                "bracket.ts",
                "export function databaseUrl(values: Readonly<Record<string, string | undefined>>): string | undefined {\n  return values[\"DATABASE_URL\"];\n}\n",
            ),
            (
                "dot.ts",
                "export function logLevel(values: Readonly<Record<string, string | undefined>>): string | undefined {\n  return values.LOG_LEVEL;\n}\n",
            ),
        ],
    );
    if !typescript(&dir, "5") {
        return;
    }
    let (found, _, stderr) = check(&dir, "tsc,biome");
    let literal_keys = "biome/lint/complexity/useLiteralKeys";
    assert!(
        !found
            .iter()
            .any(|(r, f, _)| f == "bracket.ts" && (r.starts_with("tsc/") || r == literal_keys)),
        "the bracket read must pass both tools: {found:#?}\n{stderr}"
    );
    // The flag is still forced: the dotted read is tsc's TS4111.
    assert!(has(&found, "tsc/TS4111", "dot.ts"), "{found:#?}\n{stderr}");
    assert!(!found.iter().any(|(r, _, _)| r == literal_keys), "{found:#?}");
    // Whatever `--only` selects: Biome alone still runs the config that knows tsc runs.
    let (found, _, stderr) = check(&dir, "biome");
    assert!(!found.iter().any(|(r, _, _)| r == literal_keys), "{found:#?}\n{stderr}");
    // And editors get the same: the synced biome.jsonc has the rule off.
    let out = tangle(&dir, &["sync"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let synced = std::fs::read_to_string(dir.join("biome.jsonc")).unwrap();
    assert!(synced.contains("\"useLiteralKeys\": \"off\""), "{synced}");

    // Without tsc there is no contradiction, and Biome keeps the rule.
    let js = project(
        "native-index-signature-js",
        &[
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            ("tangle.toml", "[external.biome]\n"),
            ("read.js", "export const read = (values) => values[\"key\"];\n"),
        ],
    );
    let (found, _, stderr) = check(&js, "biome");
    assert!(has(&found, literal_keys, "read.js"), "{found:#?}\n{stderr}");
}

const WORKSPACE: &str = "[workspace]\nmembers = [\"base\", \"app\"]\nresolver = \"3\"\n";
const NARROW: &str = "//! Base.\n\n/// Narrows.\n#[must_use]\npub fn narrow(x: u32) -> u8 {\n    x as u8\n}\n";
const APP: &str =
    "//! App.\n\n/// Narrows twice.\n#[must_use]\npub fn twice(x: u64) -> u8 {\n    base::narrow(x as u32)\n}\n";

#[test]
fn a_crate_with_findings_does_not_hide_the_crates_that_depend_on_it() {
    if !cargo_has("clippy") {
        return;
    }
    let dir = project(
        "native-dependents",
        &[
            ("tangle.toml", "[external.clippy]\n"),
            ("Cargo.toml", WORKSPACE),
            // A denial in Cargo's config would stop `base` before `app` is checked.
            (".cargo/config.toml", "[build]\nrustflags = [\"-D\", \"warnings\"]\n"),
            (
                "base/Cargo.toml",
                "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("base/src/lib.rs", NARROW),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            ("app/src/lib.rs", APP),
        ],
    );
    let (found, code, stderr) = check(&dir, "clippy");
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        has(&found, "clippy/cast_possible_truncation", "base/src/lib.rs"),
        "{found:#?}"
    );
    assert!(
        has(&found, "clippy/cast_possible_truncation", "app/src/lib.rs"),
        "{found:#?}\n{stderr}"
    );
}

#[test]
fn a_build_that_does_not_run_is_a_run_error() {
    if !cargo_has("clippy") {
        return;
    }
    let dir = project(
        "native-build-script",
        &[
            ("tangle.toml", "[external.clippy]\n"),
            ("Cargo.toml", WORKSPACE),
            (
                "base/Cargo.toml",
                "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("base/src/lib.rs", NARROW),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\nbuild = \"build.rs\"\n\n[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            ("app/build.rs", "fn main() {\n    panic!(\"no generator\");\n}\n"),
            ("app/src/lib.rs", APP),
        ],
    );
    let out = tangle(&dir, &["check", ".", "--no-baseline", "--only", "clippy"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("went unchecked"), "{stderr}");
}
