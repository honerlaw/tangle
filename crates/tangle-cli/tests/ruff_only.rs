//! `[external.ruff] only`: a repository turns Ruff on a group at a time, and `check`, `baseline`,
//! `sync` and `import` all go by the same selection.
//!
//! The runs fetch the real Ruff, so they need `TANGLE_FETCH_TESTS=1`, as CI sets it; the config
//! errors need no Ruff.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CITED: &str = "reason = \"adopting Ruff a group at a time (.minerva/knowledge/k.md)\"";

const FILES: &[(&str, &str)] = &[
    (".minerva/knowledge/k.md", "# k\n"),
    ("app/__init__.py", ""),
    ("app/main.py", "import os\n"),
];

fn project(name: &str, config: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in FILES.iter().chain(files).chain(&[("tangle.toml", config)]) {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

fn fetches() -> bool {
    let on = std::env::var_os("TANGLE_FETCH_TESTS").is_some();
    if !on {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff and run it");
    }
    on
}

fn only(list: &str) -> String {
    format!("[external.ruff]\nonly = {list}\n{CITED}\n")
}

fn tangle(dir: &Path, args: &[&str]) -> Output {
    let bin = env!("CARGO_BIN_EXE_tangle");
    Command::new(bin).args(args).current_dir(dir).output().unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The findings of Ruff, its config, the baseline and the suppressions, as (rule, file, line).
fn check(dir: &Path) -> (Vec<(String, String, u64)>, String) {
    let args = ["check", ".", "--only", "ruff,external-config", "--format", "json"];
    let out = tangle(dir, &args);
    let said = stderr(&out);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {said}"));
    let found = report["findings"].as_array().unwrap().iter().map(|f| {
        let at = &f["location"];
        (
            f["rule_id"].as_str().unwrap().to_string(),
            at["file"].as_str().unwrap().to_string(),
            at["span"]["start_line"].as_u64().unwrap(),
        )
    });
    (found.collect(), said)
}

fn has(found: &[(String, String, u64)], rule: &str) -> bool {
    found.iter().any(|(r, _, _)| r == rule)
}

#[test]
fn a_selection_that_names_no_rule_ends_the_run() {
    let dir = project("ruff-only-errors", "", &[]);
    for (section, says) in [
        (only("[\"ZZZ\"]"), "`ZZZ` names no stable rule of Ruff"),
        (only("[\"E111\"]"), "`E111` names no stable rule"),
        (only("[\"ANN101\"]"), "`ANN101` names no stable rule"),
        (
            only("[\"TCH001\"]"),
            "`TCH001` is an old name: Ruff calls it `TC001` now",
        ),
        (only("[\"COM812\"]"), "tangle leaves `COM812` off"),
        (only("[]"), "must be a list of one or more"),
        (only("\"F\""), "must be a list of one or more"),
        // Wrong and uncited at once: the mistake is said first.
        (
            "[external.ruff]\nonly = [\"ZZZ\"]\n".to_string(),
            "`ZZZ` names no stable rule",
        ),
        (
            format!("{}enabled = false\n", only("[\"F\"]")),
            "`only` goes with a Ruff that runs",
        ),
        (
            format!("[external.ruff]\n{CITED}\n"),
            "`reason` goes with `enabled = false` or `only`",
        ),
        (format!("[external.ty]\nonly = [\"F\"]\n{CITED}\n"), "[external.ty]"),
    ] {
        std::fs::write(dir.join("tangle.toml"), &section).unwrap();
        for command in [&["check", "."][..], &["sync"]] {
            let out = tangle(&dir, command);
            assert_eq!(out.status.code(), Some(2), "{section}: {}", stderr(&out));
            assert!(stderr(&out).contains(says), "{section}: {}", stderr(&out));
        }
    }
}

#[test]
fn check_and_sync_run_the_same_rules_and_the_summary_says_how_many() {
    if !fetches() {
        return;
    }
    let dir = project("ruff-only-cited", &only("[\"F\"]"), &[]);
    let synced = tangle(&dir, &["sync"]);
    assert!(synced.status.success(), "{}", stderr(&synced));
    let ruff = std::fs::read_to_string(dir.join("ruff.toml")).unwrap();
    assert!(ruff.contains("select = [\"F\"]") && !ruff.contains("ALL"), "{ruff}");
    let (found, said) = check(&dir);
    assert!(has(&found, "ruff/F401"), "{found:#?}");
    assert!(!has(&found, "ruff/D100"), "{found:#?}");
    assert!(!has(&found, "external-config"), "{found:#?}");
    assert!(!has(&found, "suppression-uncited"), "{found:#?}");
    let summary = "rules on ([external.ruff] only)";
    assert!(said.contains(summary), "{said}");
    let text = tangle(&dir, &["check", ".", "--only", "ruff"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("tangle: ruff: ") && text.contains(summary), "{text}");
}

#[test]
fn an_uncited_selection_is_a_finding_and_narrows_nothing() {
    if !fetches() {
        return;
    }
    let dir = project("ruff-only-uncited", "[external.ruff]\nonly = [\"F\"]\n", &[]);
    let (found, said) = check(&dir);
    let uncited: Vec<_> = found.iter().filter(|(r, _, _)| r == "suppression-uncited").collect();
    assert_eq!(uncited, [&("suppression-uncited".into(), "tangle.toml".into(), 1)]);
    assert!(has(&found, "ruff/D100"), "{found:#?}");
    assert!(!said.contains("rules on"), "{said}");
}

#[test]
fn a_group_turned_on_reports_its_findings_as_new() {
    if !fetches() {
        return;
    }
    let dir = project("ruff-only-widen", &only("[\"F\"]"), &[]);
    let entries = || -> Vec<serde_json::Value> {
        let text = std::fs::read_to_string(dir.join("tangle-baseline.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        doc["findings"].as_array().unwrap().clone()
    };
    let baseline = || {
        let out = tangle(&dir, &["baseline"]);
        assert!(out.status.success(), "{}", stderr(&out));
    };
    baseline();
    let first = entries();
    assert_eq!(check(&dir).0, []);
    std::fs::write(dir.join("tangle.toml"), only("[\"F\", \"D\"]")).unwrap();
    let (found, _) = check(&dir);
    assert!(
        !found.is_empty() && found.iter().all(|(r, _, _)| r.starts_with("ruff/D")),
        "{found:#?}"
    );
    baseline();
    let second = entries();
    assert!(
        second.len() > first.len() && first.iter().all(|e| second.contains(e)),
        "{second:#?}"
    );
    assert_eq!(check(&dir).0, []);
    // Narrowed again, what the group held is stale, so it cannot accept findings later.
    std::fs::write(dir.join("tangle.toml"), only("[\"F\"]")).unwrap();
    assert!(has(&check(&dir).0, "baseline"));
    assert!(tangle(&dir, &["baseline", "--lower"]).status.success());
    assert_eq!(entries(), first);
}

#[test]
fn a_noqa_of_a_rule_left_out_is_left_alone() {
    if !fetches() {
        return;
    }
    let source = "import os  # noqa: F401\nx = 1  # noqa: E501\ny = 1  # noqa: F401\nz = 1  # noqa\n";
    let dir = project("ruff-only-noqa", &only("[\"F\", \"RUF\"]"), &[("app/main.py", source)]);
    let (found, _) = check(&dir);
    let lines = |rule: &str| -> Vec<u64> {
        let of = found.iter().filter(|(r, _, _)| r == rule);
        of.map(|(_, _, line)| *line).collect()
    };
    assert_eq!(lines("suppression-uncited"), [1, 3, 4], "{found:#?}");
    // Ruff's own unused-`noqa` rule agrees.
    assert_eq!(lines("ruff/RUF100"), [3, 4], "{found:#?}");
}

#[test]
fn import_exempts_only_the_rules_that_run() {
    let ruff = "[lint]\nselect = [\"E\", \"F\", \"TCH\"]\nignore = [\"W\", \"TCH\", \"F841\"]\n\
        [lint.per-file-ignores]\n\"app/main.py\" = [\"E501\", \"F401\"]\n\"*\" = [\"E712\"]\n";
    let dir = project("ruff-only-import", &only("[\"F\"]"), &[("ruff.toml", ruff)]);
    let reason = "the entry point re-exports names (.minerva/knowledge/k.md)";
    let out = tangle(&dir, &["import", "--reason", reason]);
    assert!(out.status.success(), "{}", stderr(&out));
    let config = std::fs::read_to_string(dir.join("tangle.toml")).unwrap();
    assert!(config.contains("only = [\"F\"]"), "{config}");
    assert!(config.contains("ruff/F401") && !config.contains("E501"), "{config}");
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &stderr(&out);
    // What `only` leaves out is off already, and a `select` of it is not in force.
    let left_out = "lint.ignore: W, TCH; lint.per-file-ignores.*: E712; lint.per-file-ignores.app/main.py: E501";
    for row in [
        format!("already so      {left_out}"),
        "not carried     lint.select: E\n".into(),
        "already so      lint.select: F\n".into(),
        "add `TC`, its name now, there to run it".into(),
        "not carried     lint.ignore: F841\n".into(),
    ] {
        assert!(said.contains(&row), "{row}: {said}");
    }
}
