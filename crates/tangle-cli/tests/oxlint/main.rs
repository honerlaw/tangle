//! oxlint's type-aware rules at tangle's pinned version: they run by themselves on a project with
//! TypeScript 6 or later, under the flags tangle forces on tsc, on exactly the files whose
//! project tsgolint finds.
//!
//! Most runs install TypeScript from npm and fetch oxlint and tsgolint, so they need
//! `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

mod editors;
mod projects;
mod rules;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A finding as (rule, file, line).
type Found = BTreeSet<(String, String, u64)>;

const FLOATING: &str = "oxlint/typescript/no-floating-promises";

/// A file whose third line leaves a promise floating.
const SAVES: &str = "export async function save(): Promise<void> {\n  await Promise.resolve();\n}\nsave();\n";

const PACKAGE: &str = "{ \"name\": \"fixture\", \"private\": true }\n";

const CITED: &str = "(.minerva/knowledge/k.md)";

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let fixed = [
        (".gitignore", "node_modules\n"),
        (".minerva/knowledge/k.md", "# k\n"),
        ("package.json", PACKAGE),
    ];
    for (path, text) in fixed.iter().chain(files) {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

/// Install TypeScript in the fixture, where fetch tests run.
fn typescript(dir: &Path, version: &str) -> bool {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to install TypeScript and run oxlint");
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

fn tangle(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(dir)
        // A developer's shell must not reach the run.
        .env("OXLINT_TSGOLINT_PATH", "/nonexistent")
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

fn files_with<'a>(found: &'a Found, rule: &str) -> BTreeSet<&'a str> {
    found
        .iter()
        .filter(|(r, _, _)| r == rule)
        .map(|(_, f, _)| f.as_str())
        .collect()
}

const STRICT: &str = "{ \"compilerOptions\": { \"strict\": true, \"noEmit\": true }, \"include\": [\"src\"] }\n";

/// Code the rules call unnecessary when they do not know `--noUncheckedIndexedAccess` is on: tsc
/// rejects it without the conversion.
const INDEXED: &str = "export const first = (parts: string[]): string => String(parts[0]);\n";
