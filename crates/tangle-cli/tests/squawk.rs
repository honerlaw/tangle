//! squawk at tangle's pinned version: an unsafe migration fails with its rule, a migration
//! written for a live database passes, and an uncited `squawk-ignore` is a finding.
//!
//! The runs fetch the real squawk, so they need `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

const CONFIG: &str = "[external.squawk]\nassume-in-transaction = true\npg-version = \"18\"\n";

/// `files` written into a fresh project; the findings `tangle check --only squawk` reports,
/// as (rule, file, line), and its exit code.
/// A finding as (rule, file, line).
type Found = Vec<(String, String, u64)>;

fn check(name: &str, files: &[(&str, &str)]) -> Option<(Found, Option<i32>)> {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch squawk and run it");
        return None;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", ".", "--no-baseline", "--only", "squawk", "--format", "json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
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
    Some((found, out.status.code()))
}

#[test]
fn squawk_flags_a_required_column_and_an_uncited_ignore() {
    let Some((found, code)) = check(
        "squawk-bad",
        &[
            ("tangle.toml", CONFIG),
            (
                "db/migrations/0002_bad.sql",
                "-- squawk-ignore ban-drop-column\nALTER TABLE \"t\" DROP COLUMN \"old\";\nALTER TABLE \"t\" ADD COLUMN \"c\" bigint NOT NULL;\n",
            ),
            // Outside the default `**/migrations/**/*.sql`: not linted, and not a coverage gap.
            ("db/seed.sql", "INSERT INTO t VALUES (1);\n"),
        ],
    ) else {
        return;
    };
    assert_eq!(code, Some(1), "{found:#?}");
    let has = |rule: &str, line: u64| {
        found
            .iter()
            .any(|(r, f, l)| r == rule && f == "db/migrations/0002_bad.sql" && *l == line)
    };
    assert!(has("squawk/adding-required-field", 3), "{found:#?}");
    assert!(has("suppression-uncited", 1), "{found:#?}");
    assert!(found.iter().all(|(_, f, _)| f != "db/seed.sql"), "{found:#?}");
}

#[test]
fn squawk_passes_a_migration_written_for_a_live_database() {
    let Some((found, code)) = check(
        "squawk-good",
        &[
            ("tangle.toml", CONFIG),
            (
                "db/migrations/0001_init.sql",
                "SET lock_timeout = '1s';\nSET statement_timeout = '5s';\nCREATE TABLE IF NOT EXISTS public.accounts (\n  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,\n  email text NOT NULL,\n  created_at timestamptz NOT NULL DEFAULT now()\n);\n",
            ),
        ],
    ) else {
        return;
    };
    assert_eq!(code, Some(0), "{found:#?}");
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn squawk_without_the_transaction_fact_is_a_config_error() {
    // Read before anything is fetched, so this needs no network.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("squawk-config");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("migrations")).unwrap();
    std::fs::write(dir.join("tangle.toml"), "[external.squawk]\n").unwrap();
    std::fs::write(dir.join("migrations/1.sql"), "SELECT 1;\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", ".", "--only", "squawk"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("assume-in-transaction"));
}
