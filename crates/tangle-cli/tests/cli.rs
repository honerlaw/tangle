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
