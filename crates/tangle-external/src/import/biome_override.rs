//! Biome's `overrides`: rules and the formatter turned off for some paths.

use super::biome_rules::{is_off, known, left_off, level, unknown};
use super::ctx::Ctx;
use super::found::{Found, already, not_carried};
use super::overrides::Scope;
use super::scope::BIOME;
use super::walk::{Answer, strings};
use crate::biome::FRAMEWORK_REQUIREMENT;
use crate::dictated::{Dictated, is_script};
use serde_json::Value;

/// A setting of the override at `n`; `p` is its keys inside it.
pub fn in_override(ctx: &Ctx<'_>, key: &[String], all: &[Value], n: &str, p: &[&str], value: &Value) -> Answer {
    let n: usize = n.parse().ok()?;
    let this = &all[n];
    let mut patterns = strings(&this["includes"]);
    patterns.extend(strings(&this["include"]));
    let subtracts = !strings(&this["ignore"]).is_empty();
    let scope = Scope::new(&patterns, subtracts, ctx.dir, BIOME);
    let later = &all[n + 1..];
    let what = match p {
        ["includes" | "include" | "ignore"] => already("it says where the settings beside it apply"),
        ["formatter", "enabled"] if this.pointer("/javascript/formatter/enabled") == Some(&Value::Bool(true)) => {
            already("its `javascript.formatter` stays on")
        }
        ["formatter", "enabled"] | ["javascript", "formatter", "enabled"] if value == &Value::Bool(false) => {
            let again = later.iter().any(formats_again);
            scope.off("biome/format".into(), again)
        }
        ["linter", "rules", "recommended" | "all"] | ["linter", "rules", _, "recommended" | "all"] => {
            not_carried("it switches a group of rules, and an exemption names one: list the rules you mean")
        }
        ["linter", "rules", _, name] | ["linter", "rules", _, name, "level"] if !value.is_object() => match known(name)
        {
            None => unknown(),
            Some(r) => match left_off(ctx, r) {
                Some(why) if is_off(value) => already(&format!("tangle leaves it off: {why}")),
                Some(why) => not_carried(&format!("tangle leaves it off: {why}")),
                None if *name == FRAMEWORK_REQUIREMENT.0 && is_off(value) && dictated_only(ctx, &scope) => {
                    already(&format!(
                        "tangle leaves it off in every file this names: {}",
                        FRAMEWORK_REQUIREMENT.2
                    ))
                }
                None => {
                    let id = format!("biome/lint/{}/{name}", r.group);
                    level(
                        value,
                        scope.off(id, later.iter().any(|o| sets_again(o, name, &r.group))),
                    )
                }
            },
        },
        ["linter", "rules", _] if !value.is_object() => {
            not_carried("an exemption names one rule: list the rules you mean")
        }
        _ if value.is_object() => return None,
        _ => not_carried("tangle has one setting per repository, not one per path"),
    };
    Some(vec![Found::new(key, what)])
}

/// Whether every JavaScript or TypeScript file the override names, and at least one, is in
/// tangle's own [`FRAMEWORK_REQUIREMENT`] overrides: an exemption there would exempt nothing. Files
/// only React Router's `app/routes.ts` names are not in them and keep the rule.
fn dictated_only(ctx: &Ctx<'_>, scope: &Scope) -> bool {
    let files: Vec<std::path::PathBuf> = ctx.files.iter().map(|f| f.to_path_buf()).collect();
    let covers = Dictated::load(ctx.root, &files).matcher();
    // Only the files Biome lints count: a stylesheet beside the routes neither needs nor blocks it.
    let scripts = ctx.files.iter().copied().filter(|f| is_script(f)).collect();
    scope.within(&scripts, covers)
}

/// Whether an override turns the formatter back on. Any `formatter` table does, unless it says
/// off: Biome reads one without `enabled` as on.
pub fn formats_again(over: &Value) -> bool {
    let general = over.get("formatter").is_some_and(Value::is_object);
    (general && over.pointer("/formatter/enabled") != Some(&Value::Bool(false)))
        || over.pointer("/javascript/formatter/enabled") == Some(&Value::Bool(true))
}

/// Whether an override may turn `rule` back on: it sets the rule, its group or every rule to
/// anything but off.
fn sets_again(over: &Value, rule: &str, of: &str) -> bool {
    let Some(rules) = over.pointer("/linter/rules").and_then(Value::as_object) else {
        return over.pointer("/linter/enabled") == Some(&Value::Bool(true));
    };
    let all = |name: &str| ["recommended", "all"].contains(&name);
    rules.iter().any(|(group, v)| {
        // A rule's group is `nursery` until it is stable.
        let its_group = group == of || group == "nursery";
        match v {
            Value::Object(named) => named
                .iter()
                .any(|(name, v)| (name == rule && !is_off(v)) || (its_group && all(name) && v == &Value::Bool(true))),
            Value::Bool(on) => *on && all(group),
            level => its_group && level != "off",
        }
    })
}
