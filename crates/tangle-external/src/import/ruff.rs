//! `ruff.toml`, `.ruff.toml` and `[tool.ruff]`, lint settings under `lint` or, as Ruff still
//! reads them, at the top level.

use super::ctx::Ctx;
use super::found::{EVERYWHERE, EXCLUDE, Found, What, already, not_carried};
use super::overrides::Scope;
use super::renamed::today;
use super::scope::Dialect;
use super::walk::{Answer, entries, parts, walk};
use crate::ruff::{FORMAT_KEYS, RULE_OPTIONS};
use crate::ruff_rules::EXCLUDED;
use serde_json::Value;
use std::path::Path;

const OWN_RUN: &str = "tangle runs Ruff itself, so how a run behaves is not a setting";
const OTHER_SRC: &str = "tangle looks for first-party packages at the root, beside each pyproject.toml and in the \
`src` of each: name the others in known-first-party of [external.ruff.rule-options.isort]";
const SRC: &str = "tangle finds first-party packages from each pyproject.toml";

pub fn read(ctx: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let p = parts(key);
        let lint = if p[0] == "lint" { &p[1..] } else { &p[..] };
        // `exclude` and `preview` are settings of their own at the top level.
        if !["exclude", "preview"].contains(&p[0]) && doc["lint"].get(p[0]).is_some() {
            let why = format!("Ruff reads `lint.{}` instead", p[0]);
            return Some(one(key, not_carried(&why)));
        }
        top(ctx, key, &p, value)
            .or_else(|| format(ctx, key, &p, value))
            .or_else(|| rules(ctx, key, lint, value))
            .or_else(|| options(doc, key, lint, value))
    })
}

fn one(key: &[String], what: What) -> Vec<Found> {
    vec![Found::new(key, what)]
}

/// Settings of the whole run.
fn top(ctx: &Ctx<'_>, key: &[String], p: &[&str], value: &Value) -> Answer {
    let what = match p {
        ["extend"] => ctx.base(value.as_str().unwrap_or_default()),
        ["target-version"] => ctx.python(value.as_str().unwrap_or_default()),
        ["src"] => {
            if ctx.finds_packages(value) {
                already(SRC)
            } else {
                not_carried(OTHER_SRC)
            }
        }
        ["exclude" | "extend-exclude" | "include" | "extend-include" | "force-exclude"] | ["lint", "exclude"] => {
            not_carried(EXCLUDE)
        }
        ["per-file-target-version"] => not_carried("the Python version comes from requires-python"),
        ["preview"] | ["lint" | "format", "preview"] if value == &Value::Bool(false) => {
            already("tangle runs no preview rules")
        }
        ["preview"] | ["lint" | "format", "preview"] => not_carried("tangle runs Ruff's stable rules and style only"),
        [
            "fix" | "fix-only" | "unsafe-fixes" | "show-fixes" | "output-format" | "cache-dir" | "respect-gitignore"
            | "required-version" | "namespace-packages" | "builtins",
        ] => not_carried(OWN_RUN),
        _ => return None,
    };
    Some(one(key, what))
}

fn format(ctx: &Ctx<'_>, key: &[String], p: &[&str], value: &Value) -> Answer {
    let name = match p {
        ["line-length" | "indent-width"] => p[0],
        ["format", "exclude"] => {
            return Some(entries(key, value, &|e| excluded(ctx, e)));
        }
        ["format", k] if FORMAT_KEYS.contains(k) && !["line-length", "indent-width"].contains(k) => k,
        _ => return None,
    };
    Some(one(key, fact(&["format", name], value)))
}

/// One `[format] exclude` entry. Ruff matches it against directories too, so only one that can
/// name nothing but Python files is carried.
fn excluded(ctx: &Ctx<'_>, entry: &str) -> What {
    if Path::new(entry).extension().is_some_and(|e| e == "py" || e == "pyi") {
        Scope::new(&[entry.to_string()], false, ctx.dir, Dialect::Ruff).off("ruff/format".into(), false)
    } else {
        not_carried("it can match a directory: write a cited exemption of `ruff/format` for the files")
    }
}

fn fact(at: &[&str], value: &Value) -> What {
    What::Fact {
        tool: "ruff",
        at: at.iter().map(ToString::to_string).collect(),
        value: value.clone(),
    }
}

/// Rule selection.
fn rules(ctx: &Ctx<'_>, key: &[String], p: &[&str], value: &Value) -> Answer {
    let each = |what: &dyn Fn(&str) -> What| -> Answer { Some(entries(key, value, what)) };
    match p {
        ["select" | "extend-select"] => each(&|c| match left_off(c) {
            Some(why) => not_carried(&format!("tangle leaves it off: {why}")),
            None => already("every stable rule runs, unless `only` in [external.ruff] names some"),
        }),
        ["ignore" | "extend-ignore"] => each(&|c| match left_off(c) {
            Some(why) => already(&format!("tangle leaves it off: {why}")),
            None => not_carried(EVERYWHERE),
        }),
        ["fixable" | "extend-fixable" | "unfixable" | "extend-safe-fixes" | "extend-unsafe-fixes"] => {
            each(&|_| not_carried(OWN_RUN))
        }
        ["external"] => each(&|_| not_carried("tangle has no setting for it")),
        ["per-file-ignores" | "extend-per-file-ignores", pattern] => {
            let scope = Scope::new(&[(*pattern).to_string()], false, ctx.dir, Dialect::Ruff);
            each(&|c| match left_off(today(c)) {
                Some(why) => already(&format!("tangle leaves it off: {why}")),
                None if !is_code(c) => {
                    not_carried("it names a group of rules, and an exemption names one: list the codes you mean")
                }
                None => scope.off(format!("ruff/{}", today(c)), false),
            })
        }
        _ => None,
    }
}

/// Why tangle never runs `code`.
fn left_off(code: &str) -> Option<&'static str> {
    EXCLUDED.iter().find(|(c, _, _)| *c == code).map(|(_, _, why)| *why)
}

/// Whether `code` is one rule rather than a prefix of several: letters and three digits, four
/// for Pylint's.
fn is_code(code: &str) -> bool {
    let digits = code.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let letters = &code[..code.len() - digits.len()];
    let wanted = if letters.starts_with("PL") { 4 } else { 3 };
    !letters.is_empty() && digits.len() == wanted && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Plugin options.
fn options(doc: &Value, key: &[String], p: &[&str], value: &Value) -> Answer {
    let what = match p {
        ["flake8-quotes", "inline-quotes"] => {
            let style = doc
                .pointer("/format/quote-style")
                .and_then(Value::as_str)
                .unwrap_or("double");
            if value.as_str() == Some(style) {
                already("it follows `format.quote-style`")
            } else {
                not_carried("tangle keeps it the same as `format.quote-style`: set that, if it is not set already")
            }
        }
        ["pydocstyle", "convention"] => not_carried(EVERYWHERE),
        [plugin, option]
            if RULE_OPTIONS
                .iter()
                .any(|(n, keys)| n == plugin && keys.contains(option)) =>
        {
            fact(&["rule-options", plugin, option], value)
        }
        [_, _] if !value.is_object() => not_carried("thresholds and rule options stay at Ruff's defaults"),
        _ => return None,
    };
    Some(one(key, what))
}
