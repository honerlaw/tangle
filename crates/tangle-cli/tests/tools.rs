//! End to end, with no network: a fetched tool is trusted only while its bytes match the
//! catalog, an override must be the pinned version, and `external-coverage` holds every file a
//! catalog tool lints to an enabled tool.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn tangle(cache: &Path, args: &[&str], cwd: &Path) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(cwd)
        .env("TANGLE_CACHE", cache)
        .env_remove("TANGLE_TOOL_HADOLINT")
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

/// tangle's pinned version of a catalog tool, from `tangle tools list`.
fn pinned(cache: &Path, tool: &str, cwd: &Path) -> String {
    let (_, text) = tangle(cache, &["tools", "list"], cwd);
    text.lines()
        .find_map(|l| {
            let mut words = l.split_whitespace();
            (words.next() == Some(tool)).then(|| words.next().unwrap().to_string())
        })
        .unwrap()
}

#[test]
fn a_tampered_cached_tool_fails_verify_and_check() {
    tampered(
        "hadolint",
        &[
            ("tangle.toml", "[external.hadolint]\n"),
            ("Dockerfile", "FROM alpine:3.20\n"),
        ],
    );
    tampered(
        "squawk",
        &[
            ("tangle.toml", "[external.squawk]\nassume-in-transaction = true\n"),
            ("db/migrations/0001.sql", "SELECT 1;\n"),
        ],
    );
}

/// Neither `tools verify` nor `check` accepts a cached binary whose hash is not the catalog's.
fn tampered(tool: &str, files: &[(&str, &str)]) {
    let root = dir(&format!("tools-tampered-{tool}"));
    let cache = root.join("cache");
    let project = root.join("project");
    write(&project, files);
    let version = pinned(&cache, tool, &project);
    let (code, text) = tangle(&cache, &["tools", "verify", tool], &project);
    assert_eq!(code, Some(1), "a missing tool does not verify: {text}");
    assert!(text.contains("not fetched"), "{text}");

    let binary = cache.join("tools").join(tool).join(&version).join(tool);
    write(binary.parent().unwrap(), &[(tool, "#!/bin/sh\necho tampered\n")]);
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (code, text) = tangle(&cache, &["tools", "verify", tool], &project);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("DOES NOT MATCH the catalog"), "{text}");

    let (code, text) = tangle(&cache, &["check", ".", "--only", tool, "--no-baseline"], &project);
    assert_eq!(code, Some(2), "a tampered tool is a run error, never run: {text}");
    assert!(
        text.contains("does not match tangle's catalog")
            && text.contains(&format!("tangle tools fetch --force {tool}")),
        "{text}"
    );
}

#[test]
fn an_override_must_be_the_pinned_version() {
    let root = dir("tools-override");
    let cache = root.join("cache");
    let project = root.join("project");
    write(
        &project,
        &[
            ("tangle.toml", "[external.hadolint]\n"),
            ("Dockerfile", "FROM alpine:3.20\n"),
            ("bin/hadolint", "#!/bin/sh\necho 'Haskell Dockerfile Linter 2.0.0'\n"),
        ],
    );
    let fake = project.join("bin/hadolint");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(["check", ".", "--only", "hadolint", "--no-baseline"])
        .current_dir(&project)
        .env("TANGLE_CACHE", &cache)
        .env("TANGLE_TOOL_HADOLINT", &fake)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(
        text.contains("TANGLE_TOOL_HADOLINT") && text.contains("not tangle's pinned hadolint"),
        "{text}"
    );
}

#[test]
fn every_lintable_file_goes_to_an_enabled_tool() {
    let root = dir("tools-coverage");
    let cache = root.join("cache");
    let project = root.join("project");
    write(
        &project,
        &[
            ("tangle.toml", "[external.hadolint]\n"),
            ("Dockerfile", "FROM alpine:3.20\n"),
            ("infra/main.tf", "terraform {}\n"),
            ("scripts/deploy", "#!/usr/bin/env bash\necho hi\n"),
            ("scripts/notes", "plain text\n"),
            (".github/workflows/ci.yml", "on: push\n"),
            ("k8s/kustomization.yaml", "resources: [app.yaml]\n"),
            ("k8s/app.yaml", "kind: ConfigMap\n"),
        ],
    );
    let (code, text) = tangle(
        &cache,
        &["check", ".", "--only", "external-coverage", "--no-baseline"],
        &project,
    );
    assert_eq!(code, Some(1), "{text}");
    for (file, enable) in [
        ("infra/main.tf", "[external.tflint]"),
        ("scripts/deploy", "[external.shellcheck]"),
        (".github/workflows/ci.yml", "[external.actionlint]"),
        ("k8s/kustomization.yaml", "[external.kustomize]"),
    ] {
        assert!(
            text.contains(file) && text.contains(enable),
            "{file} should need {enable}: {text}"
        );
    }
    assert!(
        !text.contains("--> Dockerfile"),
        "hadolint covers the Dockerfile: {text}"
    );
    assert!(
        !text.contains("scripts/notes"),
        "a file with no shebang is no script: {text}"
    );
    assert!(text.contains("4 findings"), "{text}");
}
