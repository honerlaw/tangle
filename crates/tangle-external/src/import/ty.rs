//! `ty.toml` and `[tool.ty]`: ty's levels are tangle's, so only per-path rule-offs carry over.

use super::ctx::Ctx;
use super::found::{EVERYWHERE, EXCLUDE, Found, LEVEL, What, already, not_carried};
use super::overrides::Scope;
use super::scope::TY;
use super::walk::{Answer, parts, strings, walk};
use serde_json::Value;

pub fn read(ctx: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    let overrides = doc["overrides"].as_array().map_or(&[][..], Vec::as_slice);
    walk(doc, &|key, value| {
        let p = parts(key);
        let what = match p.as_slice() {
            ["rules", _] => level(value, not_carried(EVERYWHERE)),
            ["environment", "python-version"] => ctx.python(value.as_str().unwrap_or_default()),
            ["src", _] => not_carried(EXCLUDE),
            ["overrides", _, "include" | "exclude"] => already("it says where the rules beside it apply"),
            ["overrides", n, "rules", rule] => return in_override(ctx, key, overrides, n, rule, value),
            _ => return None,
        };
        Some(vec![Found::new(key, what)])
    })
}

fn level(value: &Value, off: What) -> What {
    match value.as_str() {
        Some("ignore") => off,
        Some("error") => already(LEVEL),
        _ => not_carried(LEVEL),
    }
}

fn in_override(ctx: &Ctx<'_>, key: &[String], all: &[Value], n: &str, rule: &str, value: &Value) -> Answer {
    let n: usize = n.parse().ok()?;
    let this = &all[n];
    let subtracts = this["exclude"].as_array().is_some_and(|a| !a.is_empty());
    let scope = Scope::new(&strings(&this["include"]), subtracts, ctx.dir, TY);
    let again = all[n + 1..].iter().any(|later| {
        ["all", rule].iter().any(|r| {
            let level = &later["rules"][*r];
            !level.is_null() && level != "ignore"
        })
    });
    let off = if rule == "all" {
        not_carried("an exemption names one rule: list the rules you mean")
    } else {
        scope.off(format!("ty/{rule}"), again)
    };
    Some(vec![Found::new(key, level(value, off))])
}
