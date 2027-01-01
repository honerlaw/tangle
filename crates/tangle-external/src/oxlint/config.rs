//! `[external.oxlint]`, and the config tangle writes for oxlint.

use crate::owned::{self, Exempted, Form, GENERATED};
use crate::paths::{normalize, slash};
use anyhow::{Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

/// Rules tangle leaves off, each with its kind.
pub const EXCLUDED: &[(&str, &str, &str)] = &[
    (
        "typescript/require-await",
        "duplicate of a Biome rule",
        "Biome's useAwait",
    ),
    (
        "typescript/prefer-readonly",
        "duplicate of a Biome rule",
        "Biome's useReadonlyClassProperties",
    ),
    (
        "typescript/prefer-reduce-type-parameter",
        "duplicate of a Biome rule",
        "Biome's useReduceTypeParameter",
    ),
    (
        "typescript/no-for-in-array",
        "duplicate of a Biome rule",
        "Biome's noForIn",
    ),
    (
        "typescript/promise-function-async",
        "contradiction",
        "contradicts Biome's useAwait beside return-await: together they reject every way of passing a promise on",
    ),
    (
        "typescript/non-nullable-type-assertion-style",
        "contradiction",
        "asks for `x!`, which Biome's noNonNullAssertion rejects",
    ),
    (
        "typescript/prefer-readonly-parameter-types",
        "environment ban",
        "rejects every parameter of a library type: even `Readonly<Response>`, `ReadonlyMap` and `URL`",
    ),
];

#[derive(Debug, Deserialize)]
pub struct Rules {
    pub version: String,
    pub rules: Vec<String>,
}

/// The pinned release's stable type-aware rules.
///
/// # Panics
///
/// Never: the compiled-in list is read by the tests.
#[must_use]
pub fn rules() -> &'static Rules {
    static RULES: LazyLock<Rules> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../catalog/oxlint-rules.json"))
            .expect("the compiled-in oxlint rules parse")
    });
    &RULES
}

/// The projects a section names, root-relative; none when it names none.
///
/// # Errors
///
/// When the section has another key, or `projects` is not a list of files.
pub fn projects(table: &toml::Table) -> Result<Vec<String>> {
    for key in table.keys() {
        if key != "projects" {
            bail!("[external.oxlint] unknown key `{key}` (known: projects)");
        }
    }
    let list = match table.get("projects") {
        None => return Ok(Vec::new()),
        Some(toml::Value::Array(a)) => a,
        Some(_) => bail!("[external.oxlint] `projects` must be a list of tsconfig files"),
    };
    list.iter()
        .map(|v| {
            let p = v
                .as_str()
                .ok_or_else(|| anyhow!("[external.oxlint] `projects` must be a list of tsconfig files"))?;
            Ok(slash(&normalize(Path::new(p))))
        })
        .collect()
}

/// The directories the projects are in.
///
/// # Errors
///
/// When the section is not one [`projects`] can read.
pub fn scope(table: &toml::Table) -> Result<Vec<String>> {
    Ok(projects(table)?
        .iter()
        .map(|p| match p.rsplit_once('/') {
            Some((dir, _)) => dir.to_string(),
            None => ".".into(),
        })
        .collect())
}

fn setting(rule: &str) -> Value {
    if EXCLUDED.iter().any(|(r, _, _)| *r == rule) {
        json!("off")
    } else if rule == "typescript/dot-notation" {
        // tsc's forced --noPropertyAccessFromIndexSignature rejects `env.KEY` on an index
        // signature. An editor does not see the flag, so the rule is told outright.
        json!(["error", { "allowIndexSignaturePropertyAccess": true }])
    } else {
        json!("error")
    }
}

/// The oxlint config: `form` decides whether the excludes and exemptions go in.
///
/// # Errors
///
/// When it cannot be written as JSON.
pub fn config(exclude: &[String], exempted: &[Exempted], form: Form) -> Result<String> {
    let on: Map<String, Value> = rules().rules.iter().map(|r| (r.clone(), setting(r))).collect();
    let mut cfg = json!({
        "plugins": ["typescript"],
        // oxlint turns this category on by default.
        "categories": { "correctness": "off" },
        // An `eslint-disable` comment is ESLint's: it must not silence oxlint uncited.
        "options": { "typeAware": true, "respectEslintDisableDirectives": false },
        "rules": on,
    });
    if form == Form::Run {
        return Ok(format!("{}\n", serde_json::to_string_pretty(&cfg)?));
    }
    // Ignore patterns are gitignore's: without a leading `/` one matches at any depth.
    let ignored: Vec<String> = exclude
        .iter()
        .flat_map(|g| owned::segment_globs(g, true).unwrap_or_default())
        .map(|g| format!("/{g}"))
        .collect();
    if !ignored.is_empty() {
        cfg["ignorePatterns"] = json!(ignored);
    }
    let overrides: Vec<Value> = exempted
        .iter()
        .filter(|e| rules().rules.contains(&e.code))
        .filter_map(|e| {
            let globs: Vec<String> = owned::segment_globs(&e.glob, true)?
                .iter()
                .map(|g| owned::anchored(g))
                .collect();
            Some(json!({ "files": globs, "rules": { e.code.clone(): "off" } }))
        })
        .collect();
    if !overrides.is_empty() {
        cfg["overrides"] = Value::Array(overrides);
    }
    Ok(format!("// {GENERATED}\n{}\n", serde_json::to_string_pretty(&cfg)?))
}

/// Exemptions the synced config cannot carry: a glob oxlint cannot express, or a rule it does not
/// run. One for a project it could not evaluate is no rule of oxlint's, so there is nothing to
/// carry.
#[must_use]
pub fn inexpressible(exempted: &[Exempted]) -> Vec<&Exempted> {
    exempted
        .iter()
        .filter(|e| e.code != owned::NOT_EVALUATED)
        .filter(|e| !rules().rules.contains(&e.code) || owned::segment_globs(&e.glob, true).is_none())
        .collect()
}
