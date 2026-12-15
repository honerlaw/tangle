//! `tangle format` writes what `tangle check` judges for formatting, and nothing else: Biome's
//! and Ruff's files (fetched, so `TANGLE_FETCH_TESTS=1`), and the Rust files `cargo fmt --check`
//! reports (cargo with rustfmt).
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn fresh(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    write(&dir, files);
    dir
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn tangle(cwd: &Path, args: &[&str], env: &[(&str, &Path)]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tangle"));
    cmd.args(args).current_dir(cwd);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

/// The `*/format` findings `tangle check --only <only>` reports, as (rule, file).
fn format_findings(dir: &Path, only: &str) -> Vec<(String, String)> {
    let out = tangle(
        dir,
        &["check", ".", "--no-baseline", "--only", only, "--format", "json"],
        &[],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["rule_id"].as_str().unwrap().to_string(),
                f["location"]["file"].as_str().unwrap().to_string(),
            )
        })
        .filter(|(r, _)| r.ends_with("/format"))
        .collect()
}

fn fetch_tests() -> bool {
    let on = std::env::var_os("TANGLE_FETCH_TESTS").is_some();
    if !on {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Biome and Ruff and run them");
    }
    on
}

const RECORD: &str = ".minerva/knowledge/k.md";
const CONFIG: &str = r#"[external.biome]
[external.ruff]

[[exemptions]]
rule = "biome/format"
path = "gen/**"
reason = "permanent: generated code keeps its generator's layout (.minerva/knowledge/k.md)"
"#;
const UGLY_TS: &str = "export const a = {b:1,   c:2};\n";
const UGLY_PY: &str = "x = {'a':1}\n";
const README: &str = "#   Title\n\n*   item\n";
const JSON: &str = "{\"a\":1,   \"b\":[1,2]}\n";
const INLINE: &str = "// tangle: allow-file biome/format permanent: generated code keeps its generator's layout (.minerva/knowledge/k.md)\nexport const c = {d:1};\n";
/// A line-scoped directive: the whole file is left alone, since a writer cannot change only the
/// lines around it.
const LINE: &str = "// tangle: allow biome/format permanent: generated code keeps its generator's layout (.minerva/knowledge/k.md)\nexport const e = {f:1};\n";
/// A directive naming an unknown rule exempts nothing in `tangle check`, so nothing here either.
const BOGUS: &str = "// tangle: allow-file biome/format, no-such-rule permanent: generated code keeps its layout (.minerva/knowledge/k.md)\nexport const g = {h:1};\n";

/// A git repository with unformatted TypeScript and Python, files check never formats, two
/// exempted files and a tracked file deleted from the working tree.
fn web_project(name: &str) -> PathBuf {
    let dir = fresh(
        name,
        &[
            ("tangle.toml", CONFIG),
            (RECORD, "# k\n"),
            ("package.json", "{ \"name\": \"fixture\", \"private\": true }\n"),
            ("a.ts", UGLY_TS),
            ("web/b.ts", UGLY_TS),
            ("web/c.ts", UGLY_TS),
            ("tool.py", UGLY_PY),
            ("README.md", README),
            ("data.json", JSON),
            ("gen/skip.ts", UGLY_TS),
            ("inline.ts", INLINE),
            ("line.ts", LINE),
            ("bogus.ts", BOGUS),
            ("deleted.ts", UGLY_TS),
        ],
    );
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "fixture"]);
    std::fs::remove_file(dir.join("deleted.ts")).unwrap();
    dir
}

#[test]
fn format_writes_what_check_judges_and_nothing_else() {
    if !fetch_tests() {
        return;
    }
    let dir = web_project("format-all");
    let out = tangle(&dir, &["format"], &[]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{stderr}");
    for f in ["a.ts", "web/b.ts", "web/c.ts", "tool.py"] {
        assert!(stdout.contains(&format!("formatted {f}\n")), "{f}: {stdout}");
    }
    assert!(read(&dir, "a.ts").contains("b: 1"), "{}", read(&dir, "a.ts"));
    assert_eq!(read(&dir, "tool.py"), "x = {\"a\": 1}\n");
    // Neither Markdown nor JSON is formatted, nor an exempted file.
    assert_eq!(read(&dir, "README.md"), README);
    assert_eq!(read(&dir, "data.json"), JSON);
    assert_eq!(read(&dir, "gen/skip.ts"), UGLY_TS);
    assert_eq!(read(&dir, "inline.ts"), INLINE);
    assert_eq!(read(&dir, "line.ts"), LINE);
    assert_ne!(read(&dir, "bogus.ts"), BOGUS);
    // The tracked file deleted from the working tree is neither an error nor recreated.
    assert!(!dir.join("deleted.ts").exists());
    assert_eq!(format_findings(&dir, "biome,ruff"), Vec::<(String, String)>::new());
    assert!(
        stdout.contains("tangle: formatted 5 files (biome 4, ruff 1)"),
        "{stdout}"
    );
}

#[test]
fn named_paths_format_only_themselves() {
    if !fetch_tests() {
        return;
    }
    let dir = web_project("format-paths");
    // A directory, relative to the current directory, with the root given by --path.
    let out = tangle(&dir.join("web"), &["format", "b.ts", "--path", ".."], &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(read(&dir, "web/b.ts"), UGLY_TS);
    for f in ["a.ts", "web/c.ts"] {
        assert_eq!(read(&dir, f), UGLY_TS, "{f}");
    }
    assert_eq!(read(&dir, "tool.py"), UGLY_PY);

    let out = tangle(&dir, &["format", "web", "README.md", "gen/skip.ts"], &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_ne!(read(&dir, "web/c.ts"), UGLY_TS);
    assert_eq!(read(&dir, "a.ts"), UGLY_TS);
    assert_eq!(read(&dir, "README.md"), README);
    assert!(
        stderr.contains("left README.md alone: `tangle check` does not judge its formatting"),
        "{stderr}"
    );
    assert!(stderr.contains("left gen/skip.ts alone: a cited exemption"), "{stderr}");

    let out = tangle(&dir, &["format", "missing.ts"], &[]);
    assert_eq!(out.status.code(), Some(2));
    let out = tangle(&dir, &["format", ".."], &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("is outside the project root"), "{stderr}");
}

#[test]
fn a_file_a_tool_cannot_parse_fails_the_run_after_the_rest_is_formatted() {
    if !fetch_tests() {
        return;
    }
    let dir = fresh(
        "format-broken",
        &[
            ("tangle.toml", "[external.ruff]\n"),
            ("good.py", UGLY_PY),
            ("broken.py", "def f(:\n"),
        ],
    );
    let out = tangle(&dir, &["format"], &[]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(2), "{stdout}\n{stderr}");
    assert!(stdout.contains("formatted good.py"), "{stdout}");
    assert!(stderr.contains("tangle: error: ruff format exited"), "{stderr}");
    assert_eq!(read(&dir, "broken.py"), "def f(:\n");
}

#[test]
fn only_the_tools_with_files_to_format_are_fetched() {
    if !fetch_tests() {
        return;
    }
    let dir = web_project("format-fetch");
    // Ruff from the shared cache, through its override; the run's own cache starts empty.
    let out = tangle(&dir, &["tools", "fetch", "ruff"], &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let list = String::from_utf8_lossy(&tangle(&dir, &["tools", "list"], &[]).stdout).to_string();
    let cache = PathBuf::from(list.lines().next().unwrap().trim_start_matches("cache: "));
    let version = list
        .lines()
        .find_map(|l| {
            l.strip_prefix("ruff")
                .map(|r| r.split_whitespace().next().unwrap().to_string())
        })
        .unwrap();
    let ruff = cache.join("tools/ruff").join(version).join("ruff");
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("format-fetch-cache");
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    let out = tangle(
        &dir,
        &["format", "tool.py"],
        &[("TANGLE_CACHE", &empty), ("TANGLE_TOOL_RUFF", &ruff)],
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(read(&dir, "tool.py"), "x = {\"a\": 1}\n");
    assert!(
        !empty.join("tools/biome").exists(),
        "Biome was fetched for a Python-only run"
    );
}

// ---- rustfmt ----

fn cargo_fmt() -> bool {
    let ok = Command::new("cargo")
        .args(["fmt", "--version"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: cargo fmt is not installed");
    }
    ok
}

/// Edition 2024 sorts `a9` before `a10` (version sorting); 2015 keeps `a10` first.
const MAIN: &str = "mod child;\nuse child::{a10,a9};\nfn main(){a9();a10();}\n";
const CHILD: &str = "pub fn a9(){}\npub fn a10(){}\n";

#[test]
fn rustfmt_formats_with_cargos_edition_and_only_the_named_file() {
    if !cargo_fmt() {
        return;
    }
    let dir = fresh(
        "format-rust",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"app\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition.workspace = true\n",
            ),
            ("app/src/main.rs", MAIN),
            ("app/src/child.rs", CHILD),
            ("notes.md", README),
        ],
    );
    // The named file only: rustfmt does not reach the module it declares.
    let out = tangle(&dir, &["format", "app/src/main.rs"], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        read(&dir, "app/src/main.rs").contains("use child::{a9, a10};"),
        "{}",
        read(&dir, "app/src/main.rs")
    );
    assert_eq!(read(&dir, "app/src/child.rs"), CHILD);

    let out = tangle(&dir, &["format"], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("formatted app/src/child.rs"), "{stdout}");
    assert_eq!(read(&dir, "notes.md"), README);
    // What format wrote is what check accepts: cargo's edition, tangle's config.
    assert_eq!(format_findings(&dir, "rustfmt"), Vec::<(String, String)>::new());
    // A Rust file under no Cargo package is one `cargo fmt` never reaches.
    write(&dir, &[("scripts/gen.rs", CHILD)]);
    write(&dir, &[("app/src/main.rs", MAIN)]);
    let out = tangle(&dir, &["format", "scripts/gen.rs", "app/src/main.rs"], &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("left scripts/gen.rs alone: no Cargo package"),
        "{stderr}"
    );
    assert_eq!(read(&dir, "scripts/gen.rs"), CHILD);
}

#[test]
fn a_rust_file_rustfmt_cannot_parse_fails_the_run() {
    if !cargo_fmt() {
        return;
    }
    let package = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    let (a, b) = (package("a"), package("b"));
    let dir = fresh(
        "format-rust-broken",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
            ),
            ("a/Cargo.toml", &a),
            ("a/src/lib.rs", "pub fn f( {\n"),
            ("b/Cargo.toml", &b),
            ("b/src/lib.rs", CHILD),
        ],
    );
    let out = tangle(&dir, &["format"], &[]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(2), "{stdout}\n{stderr}");
    assert!(stdout.contains("formatted b/src/lib.rs"), "{stdout}");
    assert!(stderr.contains("tangle: error: rustfmt"), "{stderr}");
}
