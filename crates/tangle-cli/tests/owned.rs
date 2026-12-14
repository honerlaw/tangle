//! Ruff, ty and Biome at tangle's pinned versions, under the configs tangle writes: the
//! repository's own lint configs are not read (and are `external-config` findings), cited
//! exemptions reach editors through `tangle sync`, and a repository install at another version
//! is reported.
//!
//! The runs fetch the real tools, so they need `TANGLE_FETCH_TESTS=1`, as CI sets it.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

const CONFIG: &str = r#"[external.ruff]
[external.ty]
[external.biome]
format = { indent-style = "space", indent-width = 2 }

[[exemptions]]
rule = "ruff/T201"
path = "scripts/*.py"
reason = "command-line scripts report on stdout (.minerva/knowledge/k.md)"

[[exemptions]]
rule = "ruff/D100"
path = "scripts/*.py"
reason = "todo"
"#;

/// A finding as (rule, file, line).
type Found = Vec<(String, String, u64)>;

fn project(name: &str, files: &[(&str, &str)]) -> Option<PathBuf> {
    if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
        eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff, ty and Biome and run them");
        return None;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    Some(dir)
}

fn tangle(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
        .args(args)
        .current_dir(dir)
        // A repository's environment must not reach the tools tangle owns.
        .env("RUFF_OUTPUT_FORMAT", "concise")
        .env("BIOME_CONFIG_PATH", "/nonexistent")
        .output()
        .unwrap()
}

fn check(dir: &Path, only: &str) -> (Found, Option<i32>) {
    let out = tangle(
        dir,
        &["check", ".", "--no-baseline", "--only", only, "--format", "json"],
    );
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
    (found, out.status.code())
}

const FILES: &[(&str, &str)] = &[
    ("tangle.toml", CONFIG),
    (".minerva/knowledge/k.md", "# k\n"),
    ("app/__init__.py", ""),
    ("app/main.py", "\"\"\"Main.\"\"\"\n\nimport os\n"),
    ("app/kinds.py", "\"\"\"Kinds.\"\"\"\n\nx: int = \"a\"\n"),
    ("scripts/tool.py", "print(\"hi\")\n"),
    // The repository's own configs: none is read.
    ("ruff.toml", "[lint]\nselect = [\"E\"]\n"),
    (
        "pyproject.toml",
        "[project]\nname = \"demo\"\nversion = \"0\"\n\n[tool.ty.rules]\ninvalid-assignment = \"ignore\"\n",
    ),
    ("biome.json", "{\"linter\": {\"enabled\": false}}\n"),
    (
        "web/biome.json",
        "{\"root\": false, \"linter\": {\"enabled\": false}}\n",
    ),
    (
        "web/a.ts",
        "export const same = (a: number, b: number): boolean => a == b;\n",
    ),
    (
        "package.json",
        "{\"name\": \"demo\", \"devDependencies\": {\"@biomejs/biome\": \"2.5.0\"}}\n",
    ),
    (
        "package-lock.json",
        "{\"packages\": {\"node_modules/@biomejs/biome\": {\"version\": \"2.5.0\"}}}\n",
    ),
];

#[test]
fn tangle_runs_every_rule_and_reads_no_repository_config() {
    let Some(dir) = project("owned-check", FILES) else {
        return;
    };
    let (found, code) = check(&dir, "ruff,ty,biome,external-config");
    assert_eq!(code, Some(1), "{found:#?}");
    let has = |rule: &str, file: &str| found.iter().any(|(r, f, _)| r == rule && f == file);
    // Every stable Ruff rule, whatever ruff.toml selects.
    assert!(has("ruff/F401", "app/main.py"), "{found:#?}");
    // T201 is exempted with a cited reason; the uncited D100 exemption does not apply.
    assert!(!has("ruff/T201", "scripts/tool.py"), "{found:#?}");
    assert!(has("ruff/D100", "scripts/tool.py"), "{found:#?}");
    // ty at error, whatever [tool.ty] says.
    assert!(has("ty/invalid-assignment", "app/kinds.py"), "{found:#?}");
    // Biome lints though both biome.json files turn the linter off.
    assert!(has("biome/lint/suspicious/noDoubleEquals", "web/a.ts"), "{found:#?}");
    // Each repository config, and the Biome install at another version, is a finding.
    for file in [
        "ruff.toml",
        "pyproject.toml",
        "biome.json",
        "web/biome.json",
        "package.json",
    ] {
        assert!(has("external-config", file), "{file}: {found:#?}");
    }
}

#[test]
fn sync_writes_what_check_runs_for_editors() {
    let Some(dir) = project("owned-sync", FILES) else {
        return;
    };
    for f in ["ruff.toml", "biome.json", "web/biome.json"] {
        std::fs::remove_file(dir.join(f)).unwrap();
    }
    std::fs::write(
        dir.join("pyproject.toml"),
        "[project]\nname = \"demo\"\nversion = \"0\"\n",
    )
    .unwrap();
    let out = tangle(&dir, &["sync", "--check"]);
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stdout));
    let out = tangle(&dir, &["sync"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let ruff = std::fs::read_to_string(dir.join("ruff.toml")).unwrap();
    assert!(ruff.contains("\"scripts/*.py\" = [\"T201\"]"), "{ruff}");
    assert!(!ruff.contains("D100"), "an uncited exemption is never synced: {ruff}");
    assert!(dir.join("ty.toml").is_file() && dir.join("biome.jsonc").is_file());
    assert!(tangle(&dir, &["sync", "--check"]).status.success());
    // The synced files are what tangle writes: no drift finding.
    let (found, _) = check(&dir, "external-config");
    assert!(found.iter().all(|(_, f, _)| f == "package.json"), "{found:#?}");
    // A hand edit is drift.
    std::fs::write(
        dir.join("ruff.toml"),
        ruff.replace("select = [\"ALL\"]", "select = [\"E\"]"),
    )
    .unwrap();
    let (found, _) = check(&dir, "external-config");
    assert!(
        found.iter().any(|(r, f, _)| r == "external-config" && f == "ruff.toml"),
        "{found:#?}"
    );
}
