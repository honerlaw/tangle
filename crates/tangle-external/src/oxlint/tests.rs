use super::fixture::{Tree, tree};
use super::*;
use crate::catalog;
use crate::owned::{self, Exempted, Form, GENERATED};
use crate::tools::TSC_STRICT;
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

fn resolve(t: &Tree, toml: &str) -> Result<crate::detect::Resolved> {
    crate::detect::resolve(&toml::from_str(toml).unwrap(), &t.dir, &t.files)
}

const DECLARES: &str = r#"{ "devDependencies": { "typescript": "*" } }"#;

fn lock(version: &str) -> String {
    format!(r#"{{ "packages": {{ "node_modules/typescript": {{ "version": "{version}" }} }} }}"#)
}

#[test]
fn every_exclusion_names_a_rule_and_a_kind_and_the_rest_are_errors() {
    for (rule, kind, _) in EXCLUDED {
        assert!(rules().rules.iter().any(|r| r == rule), "{rule} is not a stable rule");
        assert!(owned::EXCLUSION_KINDS.contains(kind), "{kind}");
    }
    assert_eq!(rules().version, catalog::catalog().tools["oxlint"].version);
    let cfg: Value = serde_json::from_str(&config(&[], &[], Form::Run).unwrap()).unwrap();
    for rule in &rules().rules {
        let got = &cfg["rules"][rule];
        if EXCLUDED.iter().any(|(r, _, _)| r == rule) {
            assert_eq!(got, "off", "{rule}");
        } else {
            assert!(got == "error" || got[0] == "error", "{rule} runs at error");
        }
    }
    assert_eq!(cfg["categories"]["correctness"], "off");
    assert!(cfg.get("overrides").is_none() && cfg.get("ignorePatterns").is_none());
    // The option exists because of the flag.
    assert!(
        TSC_STRICT
            .iter()
            .any(|(f, _, _)| *f == "--noPropertyAccessFromIndexSignature")
    );
}

#[test]
fn the_synced_config_carries_excludes_and_exemptions() {
    let exempted = |code: &str, glob: &str| Exempted {
        code: code.into(),
        glob: glob.into(),
    };
    let all = [
        exempted("typescript/no-floating-promises", "cli.ts"),
        exempted("typescript/no-deprecated", "src/old/**"),
        exempted("typescript/no-such-rule", "src/**"),
        exempted("not-evaluated", "legacy/tsconfig.json"),
    ];
    let text = config(&["gen/**".into(), "a.ts".into()], &all, Form::Sync).unwrap();
    let json = text.strip_prefix(&format!("// {GENERATED}\n")).unwrap();
    let cfg: Value = serde_json::from_str(json).unwrap();
    assert_eq!(cfg["ignorePatterns"], json!(["/gen/**", "/a.ts"]));
    // A pattern with no slash would match the name in every directory.
    assert_eq!(cfg["overrides"][0]["files"], json!(["./cli.ts"]));
    assert_eq!(
        cfg["overrides"][1],
        json!({ "files": ["src/old/**"], "rules": { "typescript/no-deprecated": "off" } })
    );
    assert_eq!(cfg["overrides"].as_array().unwrap().len(), 2);
    let left: Vec<&str> = inexpressible(&all).iter().map(|e| e.code.as_str()).collect();
    assert_eq!(left, ["typescript/no-such-rule"]);
}

#[test]
fn detection_takes_the_tsc_projects_tsgolint_can_judge() {
    let (new, old) = (lock("7.1.2"), lock("5.9.3"));
    let t = tree(
        "detect",
        &[
            ("new/package.json", DECLARES),
            ("new/package-lock.json", &new),
            (
                "new/tsconfig.json",
                r#"{ "files": [], "references": [{ "path": "./tsconfig.app.json" }] }"#,
            ),
            ("new/tsconfig.app.json", r#"{ "include": ["src"] }"#),
            ("new/tsconfig.test.json", r#"{ "include": ["test"] }"#),
            ("new/src/a.ts", ""),
            ("old/package.json", DECLARES),
            ("old/package-lock.json", &old),
            ("old/tsconfig.json", "{}"),
            ("old/a.ts", ""),
            ("loose/package.json", DECLARES),
            ("loose/tsconfig.json", "{}"),
            ("loose/a.ts", ""),
        ],
    );
    let found = resolve(&t, "").unwrap();
    assert_eq!(
        projects(&found.config.external["oxlint"]).unwrap(),
        ["new/tsconfig.app.json"]
    );
    assert_eq!(found.detected["oxlint"], Path::new("new/tsconfig.app.json"));
    let skipped = |p: &str| {
        let (_, why) = found.skipped.iter().find(|(s, _)| s == p).unwrap();
        why.clone()
    };
    assert!(skipped("old/tsconfig.json").contains("locks TypeScript 5.9.3"));
    assert!(skipped("loose/tsconfig.json").contains("no lockfile"));
    assert_eq!(found.skipped.len(), 2);

    // A project tsc is told to check under a name no tsconfig.json references.
    let named = "[external.tsc]\nprojects = [\"new/tsconfig.test.json\", \"new/tsconfig.app.json\"]\n";
    let found = resolve(&t, named).unwrap();
    assert_eq!(
        projects(&found.config.external["oxlint"]).unwrap(),
        ["new/tsconfig.app.json"]
    );
    assert!(found.skipped[0].1.contains("none references it"));

    // A section's own projects replace detection and its version condition...
    let found = resolve(&t, "[external.oxlint]\nprojects = [\"./old/tsconfig.json\"]\n").unwrap();
    assert_eq!(
        projects(&found.config.external["oxlint"]).unwrap(),
        ["old/tsconfig.json"]
    );
    assert!(!found.detected.contains_key("oxlint") && found.skipped.is_empty());
    // ...and a resolved config resolves to itself.
    let again = crate::detect::resolve(&found.config, &t.dir, &t.files).unwrap();
    assert_eq!(again.config.external, found.config.external);

    // One tsgolint cannot find, or that is not there, is an error.
    for (project, why) in [
        ("new/tsconfig.test.json", "none references it"),
        ("nope.json", "not a file"),
    ] {
        let e = resolve(&t, &format!("[external.oxlint]\nprojects = [\"{project}\"]\n")).unwrap_err();
        assert!(e.to_string().contains(why), "{e}");
    }
    assert!(resolve(&t, "[external.oxlint]\nrules = []\n").is_err());
}

#[test]
fn a_switched_off_tsc_leaves_oxlint_its_projects_and_a_cited_switch_stops_oxlint() {
    let new = lock("7.1.2");
    let t = tree(
        "switches",
        &[
            ("package.json", DECLARES),
            ("package-lock.json", &new),
            ("tsconfig.json", "{}"),
            ("a.ts", ""),
            (".minerva/knowledge/k.md", "# k\n"),
        ],
    );
    let off = |tool: &str| {
        format!("[external.{tool}]\nenabled = false\nreason = \"decided and written down (.minerva/knowledge/k.md)\"\n")
    };
    let no_tsc = resolve(&t, &off("tsc")).unwrap();
    assert!(!no_tsc.config.external.contains_key("tsc"));
    assert_eq!(projects(&no_tsc.config.external["oxlint"]).unwrap(), ["tsconfig.json"]);
    let no_oxlint = resolve(&t, &off("oxlint")).unwrap();
    assert!(!no_oxlint.config.external.contains_key("oxlint") && no_oxlint.cited_off("oxlint"));
    // An uncited switch turns nothing off.
    let uncited = resolve(&t, "[external.oxlint]\nenabled = false\n").unwrap();
    assert!(uncited.config.external.contains_key("oxlint"));

    // oxlint brings tsgolint, which it runs.
    let fetched = crate::fetched_tools(&toml::from_str("").unwrap(), &t.dir, &t.files).unwrap();
    assert!(fetched.contains(&"oxlint".to_string()) && fetched.contains(&"tsgolint".to_string()));
}
