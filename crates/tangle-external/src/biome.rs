//! Biome at tangle's pinned version, under the config tangle writes: every stable rule at error
//! (the catalog's `biome-rules.json`, generated from the pinned release), less [`EXCLUDED`].
//!
//! A framework's rules (Biome's *domains*: React, Next.js, Vue, test runners, …) run when the
//! repository depends on that framework, the packages Biome itself keys each domain on; the
//! `project` and `types` domains always run. A domain the repository does not use is off, so
//! Next.js rules never judge an Expo app.
//!
//! ```toml
//! [external.biome]
//! format = { indent-style = "space", line-width = 120 }
//! [external.biome.rule-options.noReactNativeRawText]
//! skip = ["Text", "Paragraph"]
//! ```

use crate::catalog;
use crate::dictated::Dictated;
use crate::owned::{self, Exempted, Form, GENERATED};
use crate::tools::{Ctx, Job, Parser, here, outside_job, parse_biome, routed};
use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Rules tangle leaves off, each with its kind.
pub const EXCLUDED: &[(&str, &str, &str)] = &[
    (
        "noNodejsModules",
        "environment ban",
        "forbids every Node.js built-in module, whatever the code runs on",
    ),
    (
        "useImportExtensions",
        "environment ban",
        "presumes Node's ESM resolution; bundlers and TypeScript resolve without extensions",
    ),
    (
        "useJsonImportAttributes",
        "environment ban",
        "presumes Node's ESM JSON imports",
    ),
    (
        "noExcessiveCognitiveComplexity",
        "duplicate of a tangle rule",
        "tangle's cognitive-complexity scores every function in every language",
    ),
    (
        "noImportCycles",
        "duplicate of a tangle rule",
        "tangle's cycle rules hold the import graph across languages",
    ),
    (
        "noUndeclaredDependencies",
        "duplicate of a tangle rule",
        "tangle's undeclared-dependency",
    ),
    (
        "noUnresolvedImports",
        "duplicate of a tangle rule",
        "tangle's unresolved-import",
    ),
];

/// A rule tangle leaves off whenever tsc runs, with its kind: tangle forces tsc's
/// `--noPropertyAccessFromIndexSignature` ([`crate::tools::TSC_STRICT`]), which rejects
/// `env.KEY` on an index-signature type, and `useLiteralKeys` rejects `env["KEY"]`, so together
/// they would reject every way of reading the property. Where tsc does not run there is no
/// contradiction and the rule stays on. The switch is repository-wide: a file outside every tsc
/// project loses the rule too, rather than tangle resolving each tsconfig's file set
/// (`.minerva/knowledge/2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag.md`).
pub const CONTRADICTS_TSC: (&str, &str, &str) = (
    "useLiteralKeys",
    "contradiction",
    "contradicts tsc's --noPropertyAccessFromIndexSignature, which tangle forces whenever tsc runs: together they reject both `env.KEY` and `env[\"KEY\"]` on an index signature",
);

/// A rule tangle turns off only in the files a framework or tool loads, with its kind: the
/// framework loads a route, and a tool its config, by the module's default export, so the rule
/// cannot be followed there. The files are [`Dictated`]'s globs, in the run config and the synced
/// `biome.jsonc` alike; everywhere else the rule stays on.
pub const FRAMEWORK_REQUIREMENT: (&str, &str, &str) = (
    "noDefaultExport",
    "framework requirement",
    "a framework or tool loads the module by its default export: off only in the files it loads, by path",
);

/// `[external.biome.format]` keys and where Biome keeps each.
pub(crate) const FORMAT: &[(&str, &str, &str)] = &[
    ("indent-style", "formatter", "indentStyle"),
    ("indent-width", "formatter", "indentWidth"),
    ("line-width", "formatter", "lineWidth"),
    ("line-ending", "formatter", "lineEnding"),
    ("bracket-spacing", "formatter", "bracketSpacing"),
    ("quote-style", "javascript", "quoteStyle"),
    ("jsx-quote-style", "javascript", "jsxQuoteStyle"),
    ("quote-properties", "javascript", "quoteProperties"),
    ("trailing-commas", "javascript", "trailingCommas"),
    ("semicolons", "javascript", "semicolons"),
    ("arrow-parentheses", "javascript", "arrowParentheses"),
    ("bracket-same-line", "javascript", "bracketSameLine"),
];

/// `[external.biome.rule-options.<rule>]` keys tangle accepts: each names repository entities or
/// can only add findings.
pub(crate) const RULE_OPTIONS: &[(&str, &[&str])] = &[
    ("noReactNativeRawText", &["skip"]),
    ("noRestrictedImports", &["paths", "patterns"]),
    ("noRestrictedGlobals", &["deniedGlobals"]),
    ("noRestrictedTypes", &["types"]),
    ("useExhaustiveDependencies", &["hooks"]),
];

const REMOVED: &[(&str, &str)] = &[
    (
        "roots",
        "Biome lints every JavaScript and TypeScript file in the workspace",
    ),
    ("warnings", "every rule tangle enables is an error"),
];

/// Files per Biome job: small enough that the pool balances Biome's single-threaded jobs
/// across cores (see the pool decision in the README).
const CHUNK: usize = 500;

/// The extensions Biome lints for tangle.
pub use crate::dictated::EXTENSIONS;

#[derive(Debug, Deserialize)]
pub struct Rules {
    pub version: String,
    pub domains: std::collections::BTreeMap<String, Vec<String>>,
    pub rules: Vec<RuleData>,
}

#[derive(Debug, Deserialize)]
pub struct RuleData {
    pub name: String,
    pub group: String,
    pub domains: Vec<String>,
}

/// The pinned release's stable rules.
pub fn rules() -> &'static Rules {
    static RULES: LazyLock<Rules> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../catalog/biome-rules.json")).expect("the compiled-in Biome rules parse")
    });
    &RULES
}

pub fn scope(table: &toml::Table) -> Result<Vec<String>> {
    read(table)?;
    Ok(here())
}

struct Options {
    format: toml::Table,
    rule_options: toml::Table,
}

fn read(table: &toml::Table) -> Result<Options> {
    owned::reject_removed("biome", table, REMOVED)?;
    for key in table.keys() {
        if !["format", "rule-options"].contains(&key.as_str()) {
            bail!("[external.biome] unknown key `{key}` (known: format, rule-options)");
        }
    }
    let table_at = |k: &str| -> Result<toml::Table> {
        match table.get(k) {
            None => Ok(toml::Table::new()),
            Some(toml::Value::Table(t)) => Ok(t.clone()),
            Some(_) => bail!("[external.biome] `{k}` must be a table"),
        }
    };
    let format = table_at("format")?;
    let keys: Vec<&str> = FORMAT.iter().map(|(k, _, _)| *k).collect();
    owned::allowed("biome", "format", &format, &keys, "formatter style only")?;
    let rule_options = table_at("rule-options")?;
    for (rule, value) in &rule_options {
        let toml::Value::Table(t) = value else {
            bail!("[external.biome.rule-options] `{rule}` must be a table");
        };
        if !rules().rules.iter().any(|r| &r.name == rule) {
            bail!(
                "[external.biome.rule-options] `{rule}` is not a stable rule of Biome {}",
                rules().version
            );
        }
        let keys = RULE_OPTIONS
            .iter()
            .find(|(r, _)| r == rule)
            .map(|(_, k)| *k)
            .unwrap_or(&[]);
        owned::allowed(
            "biome",
            &format!("rule-options.{rule}"),
            t,
            keys,
            "thresholds and allow-lists stay at Biome's defaults; live with a finding through [[exemptions]] or the baseline",
        )?;
    }
    Ok(Options { format, rule_options })
}

/// Every package any `package.json` in the workspace depends on.
pub fn dependencies(root: &Path, files: &[PathBuf]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for f in files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "package.json"))
    {
        let Ok(text) = std::fs::read_to_string(root.join(f)) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        for section in [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ] {
            if let Some(deps) = json[section].as_object() {
                out.extend(deps.keys().cloned());
            }
        }
    }
    out
}

/// Each domain's setting: `all` when the repository uses it (or it keys on no package), else
/// `none`.
/// The domains the repository uses: `project` and `types` always, a framework's when a
/// `package.json` depends on it; never Biome-plugin or GitHub rules, which are not a codebase's.
pub(crate) fn enabled_domains(deps: &BTreeSet<String>) -> BTreeSet<&'static str> {
    rules()
        .domains
        .iter()
        .filter(|(domain, packages)| match domain.as_str() {
            "project" | "types" => true,
            "biomePlugin" | "github" => false,
            _ => packages.iter().any(|p| deps.contains(p)),
        })
        .map(|(domain, _)| domain.as_str())
        .collect()
}

/// Each domain's setting: `all` when enabled, else `none`.
fn domains(enabled: &BTreeSet<&str>) -> Map<String, Value> {
    rules()
        .domains
        .keys()
        .map(|d| {
            (
                d.clone(),
                json!(if enabled.contains(d.as_str()) { "all" } else { "none" }),
            )
        })
        .collect()
}

fn toml_to_json(v: &toml::Value) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// Each stable rule's setting, by group. Every rule that runs is listed at error, since a domain
/// alone would run its rules at their default severity, some of which are not errors. Excluded
/// rules are off; a rule whose domains are all off is left out, even with options.
fn rule_settings(o: &Options, enabled: &BTreeSet<&str>, tsc: bool) -> Map<String, Value> {
    let mut excluded: BTreeSet<&str> = EXCLUDED.iter().map(|(r, _, _)| *r).collect();
    if tsc {
        excluded.insert(CONTRADICTS_TSC.0);
    }
    let mut groups: Map<String, Value> = Map::new();
    for r in &rules().rules {
        let runs = r.domains.is_empty() || r.domains.iter().any(|d| enabled.contains(d.as_str()));
        let setting = match o.rule_options.get(&r.name) {
            _ if excluded.contains(r.name.as_str()) => json!("off"),
            _ if !runs => continue,
            Some(opts) => json!({ "level": "error", "options": toml_to_json(opts) }),
            None => json!("error"),
        };
        groups
            .entry(r.group.clone())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .expect("an object")
            .insert(r.name.clone(), setting);
    }
    groups
}

/// The editor's scope: git's ignore file and tangle's excludes, plus each valid exemption as an
/// override.
fn synced_scope(cfg: &mut Value, exclude: &[String], exempted: &[Exempted]) {
    cfg["vcs"] = json!({ "enabled": true, "clientKind": "git", "useIgnoreFile": true });
    let negated = exclude
        .iter()
        .flat_map(|g| owned::segment_globs(g, false).unwrap_or_default())
        .map(|alt| json!(format!("!{alt}")));
    cfg["files"] = json!({ "includes": std::iter::once(json!("**")).chain(negated).collect::<Vec<_>>() });
    let overrides: Vec<Value> = exempted
        .iter()
        .filter_map(|e| {
            let globs = owned::segment_globs(&e.glob, false)?;
            let mut o = match e.code.split('/').collect::<Vec<_>>().as_slice() {
                ["lint", group, rule] => json!({ "linter": { "rules": { *group: { *rule: "off" } } } }),
                ["format"] => json!({ "formatter": { "enabled": false } }),
                ["assist", "source", action] => json!({ "assist": { "actions": { "source": { *action: "off" } } } }),
                _ => return None,
            };
            o["includes"] = json!(globs);
            Some(o)
        })
        .collect();
    if !overrides.is_empty() {
        match cfg["overrides"].as_array_mut() {
            Some(first) => first.extend(overrides),
            None => cfg["overrides"] = Value::Array(overrides),
        }
    }
}

/// The Biome config: `form` decides scope, exemptions and the editor's VCS settings; `tsc` says
/// whether tsc runs (after detection), which turns [`CONTRADICTS_TSC`] off.
pub fn config(
    table: &toml::Table,
    deps: &BTreeSet<String>,
    tsc: bool,
    dictated: &[Vec<String>],
    exclude: &[String],
    exempted: &[Exempted],
    form: Form,
) -> Result<String> {
    let o = read(table)?;
    let mut rules_v = Map::new();
    rules_v.insert("recommended".into(), json!(false));
    let enabled = enabled_domains(deps);
    rules_v.extend(rule_settings(&o, &enabled, tsc));
    let mut cfg = json!({
        "root": true,
        "linter": { "enabled": true, "rules": Value::Object(rules_v), "domains": Value::Object(domains(&enabled)) },
        "assist": { "enabled": true, "actions": { "source": { "organizeImports": "on" } } },
        "formatter": { "enabled": true },
    });
    for (key, section, name) in FORMAT {
        let Some(v) = o.format.get(*key) else {
            continue;
        };
        if *section == "formatter" {
            cfg["formatter"][*name] = toml_to_json(v);
        } else {
            cfg["javascript"]["formatter"][*name] = toml_to_json(v);
        }
    }
    if !dictated.is_empty() {
        let group = rules()
            .rules
            .iter()
            .find(|r| r.name == FRAMEWORK_REQUIREMENT.0)
            .map_or("style", |r| r.group.as_str());
        let off = |includes: &Vec<String>| {
            json!({
                "includes": includes,
                "linter": { "rules": { group: { FRAMEWORK_REQUIREMENT.0: "off" } } },
            })
        };
        cfg["overrides"] = Value::Array(dictated.iter().map(off).collect());
    }
    if form == Form::Sync {
        synced_scope(&mut cfg, exclude, exempted);
    }
    let text = serde_json::to_string_pretty(&cfg)?;
    Ok(if form == Form::Sync {
        format!("// {GENERATED}\n{text}\n")
    } else {
        format!("{text}\n")
    })
}

/// Exemptions the synced config cannot carry: a glob Biome cannot express, or a code that is not
/// a Biome lint rule, formatting or an assist action.
pub fn inexpressible(exempted: &[Exempted]) -> Vec<&Exempted> {
    exempted
        .iter()
        .filter(|e| {
            let known = matches!(
                e.code.split('/').collect::<Vec<_>>().as_slice(),
                ["lint", _, _] | ["format"] | ["assist", "source", _]
            );
            !known || owned::segment_globs(&e.glob, false).is_none()
        })
        .collect()
}

/// Biome's report, less the `process.env` findings on a read Expo inlines ([`crate::expo`]).
fn parser(root: &Path, files: &[PathBuf]) -> Parser {
    let packages = crate::expo::Packages::load(root, files);
    if !packages.any() {
        return std::sync::Arc::new(parse_biome);
    }
    let root = root.to_path_buf();
    std::sync::Arc::new(move |out| Ok(packages.keep(&root, parse_biome(out)?)))
}

pub fn plan(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let files = routed(ctx, |rel| {
        rel.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e))
    });
    if files.is_empty() {
        return Err(crate::tools::nothing_to_lint("biome", "JavaScript or TypeScript file"));
    }
    let deps = dependencies(ctx.root, ctx.files);
    let dictated = Dictated::load(ctx.root, ctx.files).anchored(ctx.root);
    let text = config(table, &deps, ctx.tsc, &dictated, ctx.exclude, &[], Form::Run)?;
    let file = owned::run_config("biome.json", &text)?;
    let program = catalog::ready("biome")?.program;
    let parse = parser(ctx.root, ctx.files);
    Ok(owned::chunks(&files, CHUNK)
        .into_iter()
        .map(|chunk| {
            let mut args = vec![
                "check".to_string(),
                format!("--config-path={}", file.to_string_lossy()),
                "--reporter=json".into(),
                "--max-diagnostics=none".into(),
                "--colors=off".into(),
                "--".into(),
            ];
            args.extend(chunk.iter().cloned());
            let label = format!("biome ({} files)", chunk.len());
            let mut job = outside_job("biome", label, ctx, program.clone(), args, 30, parse.clone());
            job.warnings = false;
            job.env.push(("RAYON_NUM_THREADS".into(), "1".into()));
            job
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_is_in_the_run_and_the_synced_config() {
        let dictated = vec![
            vec!["**/.*rc.{ts,tsx}".to_string()],
            vec!["app/**/*.{ts,tsx}".to_string(), "!app/pkg/**".to_string()],
        ];
        let ex = [Exempted {
            code: "lint/suspicious/noConsole".into(),
            glob: "scripts/*.ts".into(),
        }];
        for form in [Form::Run, Form::Sync] {
            let text = config(&table(""), &BTreeSet::new(), false, &dictated, &[], &ex, form).unwrap();
            let cfg: Value = serde_json::from_str(text.trim_start_matches(|c| c != '{')).unwrap();
            assert_eq!(cfg["overrides"][1]["includes"][1], "!app/pkg/**");
            for n in [0, 1] {
                assert_eq!(
                    cfg["overrides"][n]["linter"]["rules"]["style"]["noDefaultExport"],
                    "off"
                );
            }
            // Exemptions follow them in the synced file only.
            assert_eq!(
                cfg["overrides"].as_array().unwrap().len(),
                if form == Form::Sync { 3 } else { 2 }
            );
        }
        assert!(owned::EXCLUSION_KINDS.contains(&FRAMEWORK_REQUIREMENT.1));
        assert!(
            rules()
                .rules
                .iter()
                .any(|r| r.name == FRAMEWORK_REQUIREMENT.0 && r.group == "style")
        );
    }

    fn table(s: &str) -> toml::Table {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn every_stable_rule_is_on_or_left_to_its_domain() {
        let deps: BTreeSet<String> = ["react".to_string()].into();
        let text = config(&table(""), &deps, false, &[], &[], &[], Form::Run).unwrap();
        let cfg: Value = serde_json::from_str(&text).unwrap();
        let excluded: BTreeSet<&str> = EXCLUDED.iter().map(|(r, _, _)| *r).collect();
        assert!(
            excluded.iter().all(|e| rules().rules.iter().any(|r| r.name == *e)),
            "an exclusion names no rule"
        );
        for kind in EXCLUDED.iter().map(|(_, k, _)| *k) {
            assert!(owned::EXCLUSION_KINDS.contains(&kind), "{kind}");
        }
        for r in &rules().rules {
            let got = &cfg["linter"]["rules"][&r.group][&r.name];
            if excluded.contains(r.name.as_str()) {
                assert_eq!(got, "off", "{}", r.name);
            } else if r.domains.is_empty()
                || r.domains
                    .iter()
                    .any(|d| ["react", "project", "types"].contains(&d.as_str()))
            {
                assert_eq!(got, "error", "{} runs at error", r.name);
            } else {
                assert!(
                    got.is_null(),
                    "{} belongs to a domain the repository does not use",
                    r.name
                );
            }
        }
        assert_eq!(cfg["linter"]["rules"]["recommended"], false);
        assert_eq!(cfg["linter"]["domains"]["react"], "all");
        assert_eq!(cfg["linter"]["domains"]["next"], "none");
        assert_eq!(cfg["linter"]["domains"]["project"], "all");
        assert!(cfg.get("overrides").is_none() && cfg.get("files").is_none());
    }

    #[test]
    fn facts_and_synced_exemptions() {
        let t = table(
            "format = { indent-style = \"space\", line-width = 120, quote-style = \"single\" }\n[rule-options.noReactNativeRawText]\nskip = [\"Text\"]\n",
        );
        let ex = [
            Exempted {
                code: "lint/suspicious/noConsole".into(),
                glob: "scripts/*.ts".into(),
            },
            Exempted {
                code: "format".into(),
                glob: "gen/**".into(),
            },
        ];
        let deps: BTreeSet<String> = ["react-native".to_string()].into();
        let sync = config(&t, &deps, false, &[], &["fixtures/**".into()], &ex, Form::Sync).unwrap();
        assert!(sync.starts_with(&format!("// {GENERATED}\n")));
        let cfg: Value = serde_json::from_str(sync.split_once('\n').unwrap().1).unwrap();
        // Without react-native, the rule stays off though it has options.
        let without = config(&t, &BTreeSet::new(), false, &[], &[], &[], Form::Run).unwrap();
        let without: Value = serde_json::from_str(&without).unwrap();
        assert!(without["linter"]["rules"]["correctness"]["noReactNativeRawText"].is_null());
        assert_eq!(cfg["formatter"]["indentStyle"], "space");
        assert_eq!(cfg["formatter"]["lineWidth"], 120);
        assert_eq!(cfg["javascript"]["formatter"]["quoteStyle"], "single");
        assert_eq!(
            cfg["linter"]["rules"]["correctness"]["noReactNativeRawText"]["options"]["skip"][0],
            "Text"
        );
        assert_eq!(cfg["files"]["includes"][1], "!fixtures/**");
        assert_eq!(cfg["overrides"][0]["linter"]["rules"]["suspicious"]["noConsole"], "off");
        assert_eq!(cfg["overrides"][0]["includes"][0], "scripts/*.ts");
        assert_eq!(cfg["overrides"][1]["formatter"]["enabled"], false);
        assert!(
            inexpressible(&[Exempted {
                code: "format".into(),
                glob: "a?.ts".into()
            }])
            .len()
                == 1
        );
    }

    #[test]
    fn use_literal_keys_gives_way_to_tsc_and_only_to_tsc() {
        let rule = |tsc: bool, form: Form| -> Value {
            let text = config(&table(""), &BTreeSet::new(), tsc, &[], &[], &[], form).unwrap();
            let json = text
                .split_once('\n')
                .filter(|_| form == Form::Sync)
                .map_or(text.as_str(), |(_, j)| j);
            let cfg: Value = serde_json::from_str(json).unwrap();
            cfg["linter"]["rules"]["complexity"][CONTRADICTS_TSC.0].clone()
        };
        for form in [Form::Run, Form::Sync] {
            assert_eq!(rule(true, form), "off");
            assert_eq!(rule(false, form), "error");
        }
        assert!(
            rules()
                .rules
                .iter()
                .any(|r| r.name == CONTRADICTS_TSC.0 && r.group == "complexity")
        );
        assert!(owned::EXCLUSION_KINDS.contains(&CONTRADICTS_TSC.1));
        // The exclusion exists because of the flag: dropping the flag must drop the exclusion.
        assert!(
            crate::tools::TSC_STRICT
                .iter()
                .any(|(flag, _, _)| *flag == "--noPropertyAccessFromIndexSignature"),
            "tsc no longer gets --noPropertyAccessFromIndexSignature: remove CONTRADICTS_TSC"
        );
    }

    #[test]
    fn thresholds_and_levels_are_errors() {
        assert!(
            read(&table(
                "[rule-options.noExcessiveCognitiveComplexity]\nmaxAllowedComplexity = 50\n"
            ))
            .is_err()
        );
        assert!(read(&table("[rule-options.noConsole]\nlevel = \"off\"\n")).is_err());
        assert!(
            read(&table("roots = [\".\"]"))
                .err()
                .unwrap()
                .to_string()
                .contains("Upgrading")
        );
        assert!(read(&table("format = { lintRules = 1 }")).is_err());
    }
}
