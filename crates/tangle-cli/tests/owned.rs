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
        .env("TY_CONFIG_FILE", "/nonexistent")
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
        "[project]\nname = \"demo\"\nversion = \"0\"\n\n[tool.ruff.lint]\nignore = [\"F401\"]\n\n[tool.ty.rules]\ninvalid-assignment = \"ignore\"\n",
    ),
    ("ty.toml", "[rules]\ninvalid-assignment = \"ignore\"\n"),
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
    // [tool.ruff] and [tool.ty] are one finding each.
    let pyproject = found
        .iter()
        .filter(|(r, f, _)| r == "external-config" && f == "pyproject.toml")
        .count();
    assert_eq!(pyproject, 2, "{found:#?}");
    for file in [
        "ty.toml",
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

#[test]
fn facts_in_tangle_toml_change_what_the_tools_report() {
    let config = r#"[external.ruff]
format = { quote-style = "single" }
[external.ruff.rule-options.flake8-tidy-imports.banned-api]
"os.system" = { msg = "use subprocess.run" }
[external.biome]
format = { indent-style = "tab", quote-style = "single" }
[external.biome.rule-options.noRestrictedImports.paths]
lodash = "use lodash-es"
"#;
    let Some(dir) = project(
        "owned-facts",
        &[
            ("tangle.toml", config),
            ("q/__init__.py", ""),
            ("q/single.py", "\"\"\"Single.\"\"\"\n\nX = 'a'\n"),
            ("q/double.py", "\"\"\"Double.\"\"\"\n\nX = \"a\"\n"),
            ("q/banned.py", "\"\"\"Banned.\"\"\"\n\nimport os\n\nos.system(\"ls\")\n"),
            ("web/tabs.ts", "export function f(): string {\n\treturn 'a';\n}\n"),
            ("web/spaces.ts", "export function g(): string {\n  return 'a';\n}\n"),
            (
                "web/lodash.ts",
                "import { map } from 'lodash';\n\nexport const m = map;\n",
            ),
        ],
    ) else {
        return;
    };
    let (found, _) = check(&dir, "ruff,biome");
    let has = |rule: &str, file: &str| found.iter().any(|(r, f, _)| r == rule && f == file);
    // Single quotes are the style: the single-quoted file passes, the double-quoted one does not.
    assert!(
        !has("ruff/format", "q/single.py") && !has("ruff/Q000", "q/single.py"),
        "{found:#?}"
    );
    assert!(has("ruff/format", "q/double.py"), "{found:#?}");
    assert!(has("ruff/TID251", "q/banned.py"), "{found:#?}");
    // Tabs are the style.
    assert!(!has("biome/format", "web/tabs.ts"), "{found:#?}");
    assert!(has("biome/format", "web/spaces.ts"), "{found:#?}");
    assert!(
        has("biome/lint/style/noRestrictedImports", "web/lodash.ts"),
        "{found:#?}"
    );
}

/// Findings as (rule, file, line) from a direct run's JSON, for the files `keep` selects.
fn direct(program: &Path, dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = Command::new(program).args(args).current_dir(dir).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn editors_running_the_synced_configs_see_what_check_reports() {
    let config = r#"exclude = ["gen/**", "tmp?/**"]

[external.ruff]
[external.biome]

[[exemptions]]
rule = "ruff/E402"
path = "conftest.py"
reason = "fixtures load after the environment is set up (.minerva/knowledge/k.md)"

[[exemptions]]
rule = "ruff/T201"
path = "scripts/*.py"
reason = "command-line scripts report on stdout (.minerva/knowledge/k.md)"

[[exemptions]]
rule = "biome/lint/suspicious/noDoubleEquals"
path = "web/legacy/**"
reason = "the legacy module compares loosely by design (.minerva/knowledge/k.md)"

[[exemptions]]
rule = "ruff/F401"
path = "app/*.py"
reason = "todo"

[[exemptions]]
rule = "biome/lint/suspicious/noDoubleEquals"
path = "web/b?.ts"
reason = "a glob Biome cannot express (.minerva/knowledge/k.md)"
"#;
    let loose = "export const same = (a: number, b: number): boolean => a == b;\n";
    let Some(dir) = project(
        "owned-parity",
        &[
            ("tangle.toml", config),
            (".minerva/knowledge/k.md", "# k\n"),
            (".gitignore", "ignored.py\nignored.ts\n"),
            ("app/__init__.py", ""),
            ("app/main.py", "\"\"\"Main.\"\"\"\n\nimport os\n"),
            ("scripts/tool.py", "\"\"\"Tool.\"\"\"\n\nprint(\"hi\")\n"),
            ("gen/out.py", "import os\n"),
            ("gen/out.ts", loose),
            ("ignored.py", "import os\n"),
            ("ignored.ts", loose),
            ("web/a.ts", loose),
            ("web/legacy/old.ts", loose),
            ("web/b1.ts", loose),
            // `tmp?/**` is an exclude Biome cannot express: editors lint tmp1/.
            ("tmp1/x.ts", loose),
            // The exemption is the root's conftest.py, not every conftest.py.
            (
                "conftest.py",
                "\"\"\"Fixtures.\"\"\"\n\nX = 1\nimport os  # noqa: F401\n",
            ),
            ("sub/__init__.py", ""),
            (
                "sub/conftest.py",
                "\"\"\"Fixtures.\"\"\"\n\nX = 1\nimport os  # noqa: F401\n",
            ),
        ],
    ) else {
        return;
    };
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status()
        .unwrap();
    assert!(git.success());
    assert!(tangle(&dir, &["sync"]).status.success());
    let (found, _) = check(&dir, "ruff,biome,external-config");
    let checked = |prefix: &str| -> std::collections::BTreeSet<(String, String, u64)> {
        found
            .iter()
            .filter_map(|(r, f, l)| Some((r.strip_prefix(prefix)?.to_string(), f.clone(), *l)))
            .filter(|(r, _, _)| r != "format")
            .collect()
    };
    // The inexpressible exemption is reported, and left out of the synced config: its file is
    // the one place an editor and `tangle check` disagree.
    assert!(
        found
            .iter()
            .any(|(r, f, _)| r == "external-config" && f == "tangle.toml"),
        "{found:#?}"
    );
    // One for the exemption, one for the exclude.
    assert_eq!(
        found.iter().filter(|(r, _, _)| r == "external-config").count(),
        2,
        "{found:#?}"
    );
    // The uncited exemption is not applied, and is itself a finding.
    assert!(
        found
            .iter()
            .any(|(r, f, _)| r == "suppression-uncited" && f == "tangle.toml"),
        "{found:#?}"
    );
    assert!(
        found.iter().any(|(r, f, _)| r == "ruff/E402" && f == "sub/conftest.py"),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(r, f, _)| r == "ruff/E402" && f == "conftest.py"),
        "{found:#?}"
    );
    assert!(found.iter().all(|(r, _, _)| r != "suppression-unused"), "{found:#?}");

    let ruff = tangle_external::catalog::ready("ruff").unwrap().program;
    let report = direct(&ruff, &dir, &["check", "--output-format", "json", "--no-cache", "."]);
    let editor: std::collections::BTreeSet<(String, String, u64)> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let file = Path::new(d["filename"].as_str().unwrap());
            (
                d["code"].as_str().unwrap().to_string(),
                file.strip_prefix(&dir).unwrap().to_string_lossy().into_owned(),
                d["location"]["row"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(editor, checked("ruff/"));
    assert!(
        editor.iter().any(|(c, f, _)| c == "F401" && f == "app/main.py"),
        "{editor:#?}"
    );

    let biome = tangle_external::catalog::ready("biome").unwrap().program;
    let report = direct(
        &biome,
        &dir,
        &["check", "--reporter=json", "--max-diagnostics=none", "."],
    );
    let editor: std::collections::BTreeSet<(String, String, u64)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["category"].as_str().is_some_and(|c| c.starts_with("lint/")))
        .map(|d| {
            (
                d["category"].as_str().unwrap().to_string(),
                d["location"]["path"].as_str().unwrap().to_string(),
                d["location"]["start"]["line"].as_u64().unwrap(),
            )
        })
        .filter(|(_, f, _)| f.ends_with(".ts"))
        .collect();
    let mut want = checked("biome/");
    want.retain(|(r, _, _)| r.starts_with("lint/"));
    // web/b1.ts: exempted in `check`, reported in the editor (and as external-config above).
    let b1: Vec<_> = editor.iter().filter(|(_, f, _)| f == "web/b1.ts").cloned().collect();
    assert!(!b1.is_empty(), "{editor:#?}");
    // tmp1/: excluded by `check`, linted by the editor (the inexpressible exclude above).
    assert!(editor.iter().any(|(_, f, _)| f == "tmp1/x.ts"), "{editor:#?}");
    let editor: std::collections::BTreeSet<_> = editor
        .into_iter()
        .filter(|(_, f, _)| f != "web/b1.ts" && f != "tmp1/x.ts")
        .collect();
    assert_eq!(editor, want);
    assert!(editor.iter().any(|(_, f, _)| f == "web/a.ts"), "{editor:#?}");
}

#[test]
fn a_tampered_owned_tool_fails_verify_and_check() {
    let Some(dir) = project(
        "owned-tamper",
        &[
            ("tangle.toml", "[external.ruff]\n[external.ty]\n[external.biome]\n"),
            ("a.py", "X = 1\n"),
            ("a.ts", "export const x = 1;\n"),
        ],
    ) else {
        return;
    };
    // A cache of this test's own, so the shared one is never touched.
    let cache = dir.join(".cache");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tangle"))
            .args(args)
            .current_dir(&dir)
            .env("TANGLE_CACHE", &cache)
            .output()
            .unwrap()
    };
    let fetched = run(&["tools", "fetch", "ruff", "ty", "biome"]);
    assert!(fetched.status.success(), "{}", String::from_utf8_lossy(&fetched.stderr));
    assert!(run(&["tools", "verify", "ruff", "ty", "biome"]).status.success());
    for tool in ["ruff", "ty", "biome"] {
        let version = &tangle_external::catalog::catalog().tools[tool].version;
        let binary = cache.join("tools").join(tool).join(version).join(tool);
        let mut bytes = std::fs::read(&binary).unwrap_or_else(|e| panic!("{}: {e}", binary.display()));
        bytes.push(0);
        std::fs::write(&binary, &bytes).unwrap();
        let verify = run(&["tools", "verify", "ruff", "ty", "biome"]);
        assert_eq!(
            verify.status.code(),
            Some(1),
            "{tool}: {}",
            String::from_utf8_lossy(&verify.stdout)
        );
        let check = run(&["check", ".", "--no-baseline", "--only", tool]);
        assert_eq!(check.status.code(), Some(2), "{tool}");
        bytes.pop();
        std::fs::write(&binary, &bytes).unwrap();
    }
    assert!(run(&["tools", "verify", "ruff", "ty", "biome"]).status.success());
}
