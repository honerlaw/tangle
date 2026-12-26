//! What the pinned Biome's rules are to tangle: known, left off, or at error.

use super::ctx::Ctx;
use super::found::{LEVEL, What, already, not_carried};
use crate::biome::{CONTRADICTS_TSC, EXCLUDED, RuleData};
use serde_json::Value;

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

pub fn unknown() -> What {
    not_carried(&format!(
        "Biome {} has no stable rule of this name: look up its new name",
        crate::biome::rules().version
    ))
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
