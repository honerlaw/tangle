//! Every outside tool, at tangle's pinned version, still flags its known-bad fixture: a tool
//! that stopped reporting what it should (a renamed flag, a check moved behind a preset) would
//! otherwise read as a clean repository.
//!
//! This fetches the real tools (and kubeconform's schemas, and osv.dev), so it runs only with
//! `TANGLE_FETCH_TESTS=1`, as CI sets it; without network it says so and passes.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

/// A GitHub token shape, assembled at runtime so this file itself holds no token-like string.
fn fake_token() -> String {
    ["ghp", "_A1b2C3d4E5f6G7h8I9j0", "K1l2M3n4O5p6Q7r8"].concat()
}

const WORKFLOW: &str = "name: bad
on: push
permissions: write-all
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: greet
        run: echo $HOME
";

const COMPOSITE: &str = "name: bad
description: a composite action with an unquoted variable
runs:
  using: composite
  steps:
    - name: list
      shell: bash
      run: |
        ls $RUNNER_TEMP
";

const DEPLOYMENT: &str = "apiVersion: apps/v1
kind: Deployment
metadata:
  name: bad
  namespace: bad
spec:
  replicas: 1
  notAField: true
  selector:
    matchLabels: { app: bad }
  template:
    metadata:
      labels: { app: bad }
    spec:
      containers:
        - name: app
          image: nginx:latest
";

const CARGO_LOCK: &str = "version = 3

[[package]]
name = \"time\"
version = \"0.1.43\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
";

/// Every finding of the known-bad repository under `config`, and the whole report.
fn known_bad(name: &str, config: Option<&str>) -> (Vec<(String, String)>, serde_json::Value) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let token = format!("GITHUB_TOKEN={}\n", fake_token());
    let mut files = vec![
        (".github/workflows/bad.yml", WORKFLOW),
        (".github/actions/bad/action.yml", COMPOSITE),
        (
            "scripts/bad.sh",
            "#!/bin/bash\n# shellcheck disable=SC2034\nunused=1\nrm -rf $1/tmp\n",
        ),
        (
            "Dockerfile",
            "FROM ubuntu:latest\nRUN apt-get update && apt-get install -y curl\n",
        ),
        (
            "infra/main.tf",
            "variable \"untyped\" {}\n\nresource \"aws_s3_bucket\" \"b\" {\n  bucket = \"bad\"\n}\n",
        ),
        ("k8s/kustomization.yaml", "resources:\n  - deployment.yaml\n"),
        ("k8s/deployment.yaml", DEPLOYMENT),
        ("Cargo.lock", CARGO_LOCK),
        ("db/migrations/0001.sql", "SELECT 1;\n"),
        ("config/env", &token),
    ];
    files.extend(config.map(|c| ("tangle.toml", c)));
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", ".", "--no-baseline", "--only", "external", "--format", "json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let found: Vec<(String, String)> = report["findings"]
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
    (found, report)
}

fn fetching() -> bool {
    let on = std::env::var_os("TANGLE_FETCH_TESTS").is_some();
    if !on {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch the outside tools and run them");
    }
    on
}

#[test]
fn every_outside_tool_flags_its_known_bad_fixture() {
    if !fetching() {
        return;
    }
    let (found, report) = known_bad("outside-known-bad", None);
    let facts: Vec<&str> = found
        .iter()
        .filter(|(r, _)| r == "external-coverage")
        .map(|(_, f)| f.as_str())
        .collect();
    assert_eq!(
        facts,
        ["db/migrations/0001.sql", "k8s/kustomization.yaml"],
        "the facts only the repository knows"
    );
    let has = |rule: &str, file: &str| found.iter().any(|(r, f)| r.starts_with(rule) && f == file);
    for (rule, file) in [
        ("actionlint/SC2086", ".github/workflows/bad.yml"),
        ("zizmor/unpinned-uses", ".github/workflows/bad.yml"),
        ("checkov/CKV2_GHA_1", ".github/workflows/bad.yml"),
        ("shellcheck/SC2086", "scripts/bad.sh"),
        ("shellcheck/SC2086", ".github/actions/bad/action.yml"),
        ("suppression-uncited", "scripts/bad.sh"),
        ("hadolint/DL3007", "Dockerfile"),
        ("checkov/CKV_DOCKER_2", "Dockerfile"),
        ("tflint/terraform_typed_variables", "infra/main.tf"),
        ("checkov/CKV_AWS_", "infra/main.tf"),
        ("kube-linter/latest-tag", "k8s/kustomization.yaml"),
        ("checkov/CKV_K8S_", "k8s/kustomization.yaml"),
        ("osv-scanner/", "Cargo.lock"),
        ("trufflehog/Github", "config/env"),
    ] {
        assert!(has(rule, file), "{rule} in {file} missing from {found:#?}");
    }
    // The composite step's finding points at the step's own line in action.yml.
    let composite = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule_id"] == "shellcheck/SC2086" && f["location"]["file"] == ".github/actions/bad/action.yml")
        .unwrap();
    assert_eq!(composite["location"]["span"]["start_line"], 9, "{composite:#}");
}

#[test]
fn the_facts_turn_on_the_two_tools_detection_cannot() {
    if !fetching() {
        return;
    }
    let config =
        "[external.kubeconform]\nkubernetes-version = \"1.33.0\"\n[external.squawk]\nassume-in-transaction = true\n";
    let (found, _) = known_bad("outside-facts", Some(config));
    let has = |rule: &str| found.iter().any(|(r, _)| r.starts_with(rule));
    assert!(has("kubeconform/invalid") && !has("external-coverage"), "{found:#?}");
}
