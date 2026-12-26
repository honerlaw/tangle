use std::path::{Path, PathBuf};
use std::process::Command;

fn tangle() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tangle"))
}

/// `tangle check` over tangle's own rules: these tests are not about the language linters
/// detection would run on their fixtures.
fn tangle_check() -> Command {
    let mut c = tangle();
    c.args(["check", "--only", "graph,unused,shape,declarative"]);
    c
}

fn rust_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tangle-lang-rust/tests/fixtures/rust-workspace")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn exits_1_on_error_findings() {
    let out = tangle_check().arg(rust_fixture()).output().unwrap();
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
    let out = tangle_check()
        .args(["--format", "sarif"])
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
    let out = tangle_check().args(["--strict"]).arg(rust_fixture()).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("error[unresolved-import]"), "{text}");
}

/// cycle-runtime at `severity`, for a reason citing a file of [`rust_fixture`].
fn switched(severity: &str) -> String {
    format!(
        "records = [\"core-lib/\"]\n[rules.cycle-runtime]\nseverity = \"{severity}\"\nreason = \"this fixture holds a deliberate cycle (core-lib/Cargo.toml)\"\n"
    )
}

#[test]
fn config_can_disable_a_rule() {
    let dir = std::env::temp_dir().join(format!("tangle-config-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("tangle.toml");
    std::fs::write(&cfg, switched("off")).unwrap();
    let out = tangle_check()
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
    let out = tangle_check()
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
    std::fs::write(&cfg, switched("warning")).unwrap();
    let out = tangle_check()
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
    let out = tangle_check()
        .args(["--format", "json", "-o"])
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
    let out = tangle_check()
        .args(["--format", "json"])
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

/// A small TypeScript project in a fresh directory.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, files);
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn check(dir: &Path) -> (Option<i32>, String) {
    let out = tangle_check().arg(dir).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `baseline` takes no `--only`, so a fixture behind it switches detection's Biome off the way
/// a repository does: with a reason citing a record.
const NO_BIOME: &str = "[external.biome]\nenabled = false\nreason = \"these fixtures exercise the baseline, not Biome (.minerva/knowledge/no-biome.md)\"\n[external.trufflehog]\nenabled = false\nreason = \"these fixtures exercise the baseline, not trufflehog (.minerva/knowledge/no-biome.md)\"\n";

#[test]
fn baseline_accepts_existing_findings_and_fails_on_regressions() {
    let dir = project(
        "baseline-regression",
        &[
            ("tangle.toml", NO_BIOME),
            (".minerva/knowledge/no-biome.md", "# Biome is off in this fixture\n"),
            ("a.ts", "import { b } from './b';\nexport const a = () => b;\n"),
            ("b.ts", "import { a } from './a';\nexport const b = () => a;\n"),
            ("c.ts", "export const c = 1;\n"),
            ("d.ts", "export const d = 1;\n"),
            // Every module is an entry, so only the cycles are findings.
            ("package.json", r#"{"exports": {"./*": "./*.ts"}}"#),
        ],
    );
    assert_eq!(check(&dir).0, Some(1));
    let out = tangle().arg("baseline").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(dir.join("tangle-baseline.json").is_file());

    // Unchanged: exit 0.
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("1 findings accepted by the baseline"), "{text}");

    // A planted new cycle: exit 1, and only the new cycle is reported.
    write(
        &dir,
        &[
            ("c.ts", "import { d } from './d';\nexport const c = () => d;\n"),
            ("d.ts", "import { c } from './c';\nexport const d = () => c;\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("c → d → c"), "{text}");
    assert!(!text.contains("a → b → a"), "{text}");
    assert!(text.contains(" 1 findings (1 errors)"), "{text}");

    // The baselined cycle grows instead: worsened, exit 1.
    write(
        &dir,
        &[
            ("c.ts", "export const c = 1;\n"),
            ("d.ts", "export const d = 1;\n"),
            ("b.ts", "import { e } from './e';\nexport const b = () => e;\n"),
            ("e.ts", "import { a } from './a';\nexport const e = () => a;\n"),
        ],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("grew from 2 to 3 modules since the baseline: now includes e.ts"),
        "{text}"
    );

    // Fixed: the exact ratchet fails on the stale entry, so its headroom cannot be reused.
    write(&dir, &[("b.ts", "export const b = 1;\n")]);
    let (code, text) = check(&dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("baseline stale: it holds `cycle-runtime` at 2"), "{text}");

    // The lenient ratchet only reports it as fixed.
    write(
        &dir,
        &[("tangle.toml", &format!("{NO_BIOME}[baseline]\nratchet = \"lenient\"\n"))],
    );
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("1 baselined findings are fixed"), "{text}");

    // `baseline --lower` drops the stale entry, and the exact check passes again.
    write(&dir, &[("tangle.toml", NO_BIOME)]);
    let out = tangle().args(["baseline", "--lower"]).arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let (code, text) = check(&dir);
    assert_eq!(code, Some(0), "{text}");

    // --no-baseline reports everything again.
    let out = tangle_check().args(["--no-baseline"]).arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn layer_and_ban_config_is_enforced() {
    let dir = project(
        "layers",
        &[(
            "tangle.toml",
            "[rules.layers]\nlayers = [{ name = \"ui\", paths = [\"ui/**\"] }, { name = \"core\", paths = [\"core/**\"] }]\n\n[rules.banned-edges]\nbans = [{ from = [\"ui/**\"], to = [\"core/internal/**\"], reason = \"use core/index\" }]\n",
        )],
    );
    for d in ["ui", "core/internal"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    write(
        &dir,
        &[
            (
                "ui/page.ts",
                "import { x } from '../core/internal/x';\nexport const page = x;\n",
            ),
            (
                "core/internal/x.ts",
                "import { page } from '../../ui/page';\nexport const x = () => page;\n",
            ),
        ],
    );
    let out = tangle()
        .args(["check", "--only", "graph", "--format", "json"])
        .arg(&dir)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut rules: Vec<&str> = json["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["rule_id"].as_str().unwrap())
        .collect();
    rules.sort();
    assert_eq!(rules, ["banned-edges", "cycle-runtime", "layers"]);
}

#[test]
fn unknown_rule_keys_are_errors_even_for_disabled_rules() {
    for (name, toml) in [
        ("typo-cycle", "[rules.cycle-runtime]\nseverty = \"off\"\n"),
        ("typo-disabled", "[rules.layers]\nseverity = \"off\"\nlayrs = []\n"),
    ] {
        let dir = project(name, &[("tangle.toml", toml), ("a.ts", "export const a = 1;\n")]);
        let out = tangle_check().arg(&dir).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{name}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("unknown key(s)"),
            "{name}"
        );
    }
}
