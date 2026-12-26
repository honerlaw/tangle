//! `[tool.black]` and `[tool.isort]`: Ruff formats and sorts imports in their place.

use super::ctx::Ctx;
use super::found::{EXCLUDE, Found, What, already, not_carried};
use super::walk::{strings, walk};
use serde_json::{Value, json};

fn ruff(at: &[&str], value: Value) -> What {
    What::Fact {
        tool: "ruff",
        at: at.iter().map(ToString::to_string).collect(),
        value,
    }
}

pub fn black(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let on = value.as_bool();
        let what = match key[0].replace('_', "-").as_str() {
            "line-length" => ruff(&["format", "line-length"], value.clone()),
            "skip-string-normalization" if on == Some(true) => ruff(&["format", "quote-style"], json!("preserve")),
            "skip-magic-trailing-comma" => ruff(&["format", "skip-magic-trailing-comma"], value.clone()),
            "skip-string-normalization" => already("`ruff format` normalizes quotes unless told not to"),
            "target-version" => not_carried("the Python version comes from requires-python"),
            "include" | "exclude" | "extend-exclude" | "force-exclude" => not_carried(EXCLUDE),
            _ => not_carried("`ruff format` has no such option"),
        };
        Some(vec![Found::new(key, what)])
    })
}

/// isort's option names, and Ruff's.
const KNOWN: &[(&str, &str)] = &[
    ("known_first_party", "known-first-party"),
    ("known_third_party", "known-third-party"),
    ("known_local_folder", "known-local-folder"),
    ("extra_standard_library", "extra-standard-library"),
];

/// A list, or a string isort splits at commas and line ends.
fn names(value: &Value) -> Vec<String> {
    let all = strings(value);
    let split = all.iter().flat_map(|s| s.split([',', '\n']));
    split
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn isort(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| {
        let name = key[0].as_str();
        let what = match KNOWN.iter().find(|(isort, _)| *isort == name) {
            Some((_, option)) => ruff(&["rule-options", "isort", option], json!(names(value))),
            None if name == "profile" && value == "black" => {
                already("Ruff sorts imports the way `ruff format` expects")
            }
            None if ["skip", "skip_glob", "extend_skip", "extend_skip_glob"].contains(&name) => not_carried(EXCLUDE),
            None => not_carried("Ruff sorts imports in its default style"),
        };
        Some(vec![Found::new(key, what)])
    })
}
