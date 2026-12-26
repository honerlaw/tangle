//! The two outside linters whose configs hold facts tangle asks for: actionlint and squawk.

use super::ctx::Ctx;
use super::found::{EVERYWHERE, Found, What, not_carried};
use super::walk::{entries, parts, walk};
use serde_json::Value;

fn fact(tool: &'static str, at: &str, value: &Value) -> What {
    What::Fact {
        tool,
        at: vec![at.into()],
        value: value.clone(),
    }
}

pub fn actionlint(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let what = match parts(key).as_slice() {
            ["self-hosted-runner", "labels"] => fact("actionlint", "runner-labels", value),
            ["paths"] => not_carried("exempt the finding with a cited [[exemptions]] entry"),
            _ => return None,
        };
        Some(vec![Found::new(key, what)])
    })
}

pub fn squawk(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let what = match key[0].as_str() {
            "assume_in_transaction" => fact("squawk", "assume-in-transaction", value),
            "pg_version" => {
                // tangle takes a string; a config may hold the number.
                let version = value.as_str().map_or_else(|| value.to_string(), str::to_string);
                fact("squawk", "pg-version", &Value::String(version))
            }
            "excluded_rules" => return Some(entries(key, value, &|_| not_carried(EVERYWHERE))),
            "excluded_paths" => not_carried("name the migrations to lint in `paths` of [external.squawk]"),
            _ => return None,
        };
        Some(vec![Found::new(key, what)])
    })
}
