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
use crate::owned::{self, Exempted, Form, GENERATED};
use crate::tools::{Ctx, Job, here, outside_job, parse_biome, routed};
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

/// `[external.biome.format]` keys and where Biome keeps each.
const FORMAT: &[(&str, &str, &str)] = &[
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
const RULE_OPTIONS: &[(&str, &[&str])] = &[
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
pub const EXTENSIONS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];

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
fn domains(deps: &BTreeSet<String>) -> Map<String, Value> {
    rules()
        .domains
        .iter()
        .map(|(domain, packages)| {
            let on = match domain.as_str() {
                "project" | "types" => true,
                // Rules for writing Biome plugins and GitHub-specific files: not a codebase's.
                "biomePlugin" | "github" => false,
                _ => packages.iter().any(|p| deps.contains(p)),
            };
            (domain.clone(), json!(if on { "all" } else { "none" }))
        })
        .collect()
}

fn toml_to_json(v: &toml::Value) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// Each stable rule's setting, by group: excluded rules off, the rest at error, and a rule in a
/// domain left to its domain unless it carries options.
fn rule_settings(o: &Options) -> Map<String, Value> {
    let excluded: BTreeSet<&str> = EXCLUDED.iter().map(|(r, _, _)| *r).collect();
    let mut groups: Map<String, Value> = Map::new();
    for r in &rules().rules {
        let setting = match o.rule_options.get(&r.name) {
            _ if excluded.contains(r.name.as_str()) => json!("off"),
            Some(opts) => json!({ "level": "error", "options": toml_to_json(opts) }),
            None if r.domains.is_empty() => json!("error"),
            None => continue,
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
        cfg["overrides"] = Value::Array(overrides);
    }
}

/// The Biome config: `form` decides scope, exemptions and the editor's VCS settings.
pub fn config(
    table: &toml::Table,
    deps: &BTreeSet<String>,
    exclude: &[String],
    exempted: &[Exempted],
    form: Form,
) -> Result<String> {
    let o = read(table)?;
    let mut rules_v = Map::new();
    rules_v.insert("recommended".into(), json!(false));
    rules_v.extend(rule_settings(&o));
    let mut cfg = json!({
        "root": true,
        "linter": { "enabled": true, "rules": Value::Object(rules_v), "domains": Value::Object(domains(deps)) },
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
    let text = config(table, &deps, ctx.exclude, &[], Form::Run)?;
    let file = owned::run_config("biome.json", &text)?;
    let program = catalog::ready("biome")?.program;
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
            let mut job = outside_job(
                "biome",
                label,
                ctx,
                program.clone(),
                args,
                30,
                std::sync::Arc::new(parse_biome),
            );
            job.warnings = false;
            job.env.push(("RAYON_NUM_THREADS".into(), "1".into()));
            job
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(s: &str) -> toml::Table {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn every_stable_rule_is_on_or_left_to_its_domain() {
        let deps: BTreeSet<String> = ["react".to_string()].into();
        let text = config(&table(""), &deps, &[], &[], Form::Run).unwrap();
        let cfg: Value = serde_json::from_str(&text).unwrap();
        let excluded: BTreeSet<&str> = EXCLUDED.iter().map(|(r, _, _)| *r).collect();
        assert!(
            excluded.iter().all(|e| rules().rules.iter().any(|r| r.name == *e)),
            "an exclusion names no rule"
        );
        for kind in EXCLUDED.iter().map(|(_, k, _)| *k) {
            assert!(
                [
                    "contradiction",
                    "formatter conflict",
                    "environment ban",
                    "duplicate of a tangle rule",
                    "unstable"
                ]
                .contains(&kind)
            );
        }
        for r in &rules().rules {
            let got = &cfg["linter"]["rules"][&r.group][&r.name];
            if excluded.contains(r.name.as_str()) {
                assert_eq!(got, "off", "{}", r.name);
            } else if r.domains.is_empty() {
                assert_eq!(got, "error", "{}", r.name);
            } else {
                assert!(got.is_null(), "{} is left to its domain", r.name);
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
        let deps = BTreeSet::new();
        let sync = config(&t, &deps, &["fixtures/**".into()], &ex, Form::Sync).unwrap();
        assert!(sync.starts_with(&format!("// {GENERATED}\n")));
        let cfg: Value = serde_json::from_str(sync.split_once('\n').unwrap().1).unwrap();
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
