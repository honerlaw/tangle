//! `biome.json`: Biome 2's, and what is left of 1.x's shape (`organizeImports`, `trailingComma`,
//! an override's `include`).

use super::biome_override::in_override;
use super::ctx::Ctx;
use super::walk::{Answer, parts, strings, walk};
use super::{EVERYWHERE, EXCLUDE, Found, LEVEL, What, already, not_carried};
use crate::biome::{CONTRADICTS_TSC, EXCLUDED, FORMAT, RULE_OPTIONS, RuleData};
use serde_json::Value;

const FORMATTER_OFF: &str = "Biome's formatter is off in this config, so it is not the style in use";
const EVERY_RULE: &str = "every stable rule runs";
const ONLY_JS: &str = "tangle runs Biome on JavaScript and TypeScript only";
const DOMAINS: &str = "a domain runs when a package.json depends on its framework";

/// The base configs `doc` names, the one that wins first.
pub fn bases(doc: &Value) -> Vec<String> {
    let mut out = strings(&doc["extends"]);
    out.reverse();
    out
}

/// The first of `docs` (a config, then its bases) that sets the key at `pointer`.
fn first<'a>(docs: &'a [Value], pointer: &str) -> Option<&'a Value> {
    docs.iter().find_map(|d| d.pointer(pointer))
}

/// Whether a config and its bases leave Biome's formatter on for JavaScript.
pub fn formats(docs: &[Value]) -> bool {
    ["/formatter/enabled", "/javascript/formatter/enabled"]
        .iter()
        .all(|p| first(docs, p) != Some(&Value::Bool(false)))
}

pub fn uses_editorconfig(docs: &[Value]) -> bool {
    first(docs, "/formatter/useEditorconfig") == Some(&Value::Bool(true))
}

pub fn read(ctx: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    let overrides = doc["overrides"].as_array().map_or(&[][..], Vec::as_slice);
    walk(doc, &|key, value| {
        let p = parts(key);
        match p.as_slice() {
            ["overrides", n, rest @ ..] if !rest.is_empty() => in_override(ctx, key, overrides, n, rest, value),
            ["extends"] => Some(
                strings(value)
                    .iter()
                    .map(|b| Found::item(key, b, ctx.base(b)))
                    .collect(),
            ),
            ["linter", "rules", rest @ ..] if !rest.is_empty() => rule(ctx, key, rest, value),
            _ => style(ctx, key, &p, value).or_else(|| top(key, &p, value)),
        }
    })
}

fn one(key: &[String], what: What) -> Vec<Found> {
    vec![Found::new(key, what)]
}

fn top(key: &[String], p: &[&str], value: &Value) -> Answer {
    let on = value == &Value::Bool(true);
    let what = match p {
        ["$schema" | "root"] => already("it says how to read the file"),
        ["formatter", "enabled"] | ["javascript", "formatter", "enabled"] if on => already("tangle checks formatting"),
        ["formatter", "enabled"] | ["javascript", "formatter", "enabled"] => {
            not_carried("tangle checks formatting with Biome: switch Biome off only with a cited reason")
        }
        ["formatter", "useEditorconfig"] if on => already("`.editorconfig` is imported beneath this config"),
        ["formatter", "useEditorconfig"] => already("Biome does not read `.editorconfig` by default"),
        ["linter" | "assist" | "organizeImports", "enabled"] if on => already(EVERY_RULE),
        ["linter" | "assist" | "organizeImports", "enabled"] => not_carried(EVERYWHERE),
        ["linter", "domains"] => not_carried(DOMAINS),
        ["files"]
        | [
            "linter" | "formatter" | "assist" | "organizeImports",
            "includes" | "include" | "ignore",
        ] => not_carried(EXCLUDE),
        ["vcs"] => already("tangle lints the files git shows"),
        ["json" | "css" | "graphql" | "html" | "grit"] => not_carried(ONLY_JS),
        _ => return None,
    };
    Some(one(key, what))
}

/// Formatter style: `javascript.formatter` wins over `formatter`, as in Biome.
fn style(ctx: &Ctx<'_>, key: &[String], p: &[&str], value: &Value) -> Answer {
    let (name, rank) = match p {
        ["formatter", k] => (*k, 0),
        ["javascript", "formatter", k] => (*k, 1),
        _ => return None,
    };
    let name = match name {
        "indentSize" => "indentWidth",
        "trailingComma" => "trailingCommas",
        n => n,
    };
    let (option, _, _) = FORMAT
        .iter()
        .find(|(_, table, k)| *k == name && (rank == 1 || *table == "formatter"))?;
    let what = if ctx.formats {
        What::Fact {
            tool: "biome",
            at: vec!["format".into(), (*option).into()],
            value: value.clone(),
        }
    } else {
        not_carried(FORMATTER_OFF)
    };
    Some(vec![Found {
        rank,
        ..Found::new(key, what)
    }])
}

/// The pinned release's stable rule called `name`.
pub fn known(name: &str) -> Option<&'static RuleData> {
    crate::biome::rules().rules.iter().find(|r| r.name == name)
}

/// Why tangle does not run a rule here.
pub fn left_off(ctx: &Ctx<'_>, rule: &RuleData) -> Option<&'static str> {
    if ctx.tsc && rule.name == CONTRADICTS_TSC.0 {
        return Some(CONTRADICTS_TSC.2);
    }
    let unused = !rule.domains.is_empty() && !rule.domains.iter().any(|d| ctx.domains.contains(d.as_str()));
    let excluded = EXCLUDED
        .iter()
        .find(|(r, _, _)| *r == rule.name)
        .map(|(_, _, why)| *why);
    excluded.or(unused.then_some("no package.json depends on its framework"))
}

/// A setting under `linter.rules`: `p` is `<group>`, `<group>.<rule>` or deeper.
fn rule(ctx: &Ctx<'_>, key: &[String], p: &[&str], value: &Value) -> Answer {
    let (name, option) = match p {
        ["recommended" | "all"] | [_, "recommended" | "all"] if value == &Value::Bool(true) => {
            return Some(one(key, already(EVERY_RULE)));
        }
        ["recommended" | "all"] | [_, "recommended" | "all"] => return Some(one(key, not_carried(EVERY_RULE))),
        [_] if value.is_object() => return None,
        [_] => return Some(one(key, level(value, not_carried(EVERYWHERE)))),
        [_, name] => (*name, None),
        [_, name, rest @ ..] => (*name, Some(rest)),
        [] => return None,
    };
    let Some(rule) = known(name) else {
        return Some(one(key, unknown()));
    };
    match option {
        None if value.is_object() => None,
        None | Some(["level"]) => Some(one(
            key,
            match (left_off(ctx, rule), is_off(value)) {
                (Some(why), true) => already(&format!("tangle leaves it off: {why}")),
                (Some(why), false) => not_carried(&format!("tangle leaves it off: {why}")),
                (None, _) => level(value, not_carried(EVERYWHERE)),
            },
        )),
        Some(["options"]) => None,
        Some(["options", option]) => Some(one(key, rule_option(name, option, value))),
        Some(_) => Some(one(key, not_carried("tangle has no setting for it"))),
    }
}

pub fn unknown() -> What {
    not_carried(&format!(
        "Biome {} has no stable rule of this name: look up its new name",
        crate::biome::rules().version
    ))
}

fn rule_option(rule: &str, option: &str, value: &Value) -> What {
    if RULE_OPTIONS
        .iter()
        .any(|(r, keys)| *r == rule && keys.contains(&option))
    {
        What::Fact {
            tool: "biome",
            at: vec!["rule-options".into(), rule.into(), option.into()],
            value: value.clone(),
        }
    } else {
        not_carried("thresholds and allow-lists stay at Biome's defaults")
    }
}

/// A rule's level, written plainly or in a table.
pub fn is_off(value: &Value) -> bool {
    value == "off" || value["level"] == "off"
}

pub fn level(value: &Value, off: What) -> What {
    match value.as_str() {
        Some("off") => off,
        Some("error" | "on") => already(LEVEL),
        _ => not_carried(LEVEL),
    }
}
