use std::path::{Path, PathBuf};
use std::process::Command;

fn tangle() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
}

fn rust_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tangle-lang-rust/tests/fixtures/rust-workspace")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn exits_1_on_error_findings() {
    let out = tangle().arg("check").arg(rust_fixture()).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stdout));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("error[cycle-runtime]"));
}

#[test]
fn tangle_checks_itself_clean() {
    let out = tangle().arg("check").arg(repo_root()).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn emits_valid_sarif() {
    let out = tangle()
        .args(["check", "--format", "sarif"])
        .arg(rust_fixture())
        .output()
        .unwrap();
    let sarif: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(sarif["version"], "2.1.0");
    let run = &sarif["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "tangle");
    let results = run["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    for r in results {
        assert_eq!(r["ruleId"], "cycle-runtime");
        assert_eq!(r["level"], "error");
        let uri = r["locations"][0]["physicalLocation"]["artifactLocation"]["uri"]
            .as_str()
            .unwrap();
        assert!(uri.starts_with("core-lib/src/"), "uri should be relative: {uri}");
        assert!(
            r["locations"][0]["physicalLocation"]["region"]["startLine"]
                .as_u64()
                .unwrap()
                >= 1
        );
        assert_eq!(r["partialFingerprints"]["tangle/v1"].as_str().unwrap().len(), 32);
        let idx = r["ruleIndex"].as_u64().unwrap() as usize;
        assert_eq!(run["tool"]["driver"]["rules"][idx]["id"], "cycle-runtime");
    }
}

#[test]
fn strict_reports_unresolved_imports() {
    let out = tangle()
        .args(["check", "--strict"])
        .arg(rust_fixture())
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("error[unresolved-import]"), "{text}");
}

#[test]
fn config_can_disable_a_rule() {
    let dir = std::env::temp_dir().join(format!("tangle-config-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("tangle.toml");
    std::fs::write(&cfg, "[rules.cycle-runtime]\nseverity = \"off\"\n").unwrap();
    let out = tangle()
        .arg("check")
        .arg(rust_fixture())
        .arg("--config")
        .arg(&cfg)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bad_root_exits_2() {
    let out = tangle()
        .args(["check", "/definitely/not/a/real/path"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tangle-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn unknown_rule_id_in_config_is_an_error() {
    let dir = temp_dir("badrule");
    let cfg = dir.join("tangle.toml");
    std::fs::write(&cfg, "[rules.cycle-runtim]\nseverity = \"off\"\n").unwrap();
    let out = tangle()
        .arg("check")
        .arg(rust_fixture())
        .arg("--config")
        .arg(&cfg)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cycle-runtim"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn warning_severity_does_not_fail() {
    let dir = temp_dir("warn");
    let cfg = dir.join("tangle.toml");
    std::fs::write(&cfg, "[rules.cycle-runtime]\nseverity = \"warning\"\n").unwrap();
    let out = tangle()
        .arg("check")
        .arg(rust_fixture())
        .arg("--config")
        .arg(&cfg)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("warning[cycle-runtime]"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn json_format_to_output_file() {
    let dir = temp_dir("json");
    let file = dir.join("report.json");
    let out = tangle()
        .args(["check", "--format", "json", "-o"])
        .arg(&file)
        .arg(rust_fixture())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(report["findings"].as_array().unwrap().len(), 2);
    assert_eq!(report["graph"]["modules"].as_array().unwrap().len(), 13);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn graph_subcommand_dumps_json() {
    let out = tangle().arg("graph").arg(rust_fixture()).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let graph: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(graph["edges"].as_array().unwrap().len(), 14);
    assert_eq!(graph["edges"][0]["kind"], "runtime");
}

#[test]
fn exclude_globs_skip_files() {
    // The repo's own tangle.toml excludes the fixtures; without it the planted cycles would be found.
    let out = tangle()
        .args(["check", "--format", "json"])
        .arg(repo_root())
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let paths: Vec<&str> = report["graph"]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["path"].as_str().unwrap())
        .collect();
    assert!(!paths.iter().any(|p| p.contains("fixtures")), "{paths:?}");
}
