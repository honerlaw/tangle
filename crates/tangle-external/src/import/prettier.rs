//! Prettier's options as Biome's: Biome formats JavaScript and TypeScript in its place.

use super::ctx::Ctx;
use super::found::{Found, What, already, not_carried};
use super::walk::walk;
use serde_json::{Value, json};

const FORMAT_ONLY: &str = "Biome's formatter has no such option";

fn style(option: &str, value: Value) -> What {
    What::Fact {
        tool: "biome",
        at: vec!["format".into(), option.into()],
        value,
    }
}

/// A Prettier switch as one of two Biome values.
fn either(option: &str, value: &Value, on: &str, off: &str) -> What {
    style(option, json!(if value == &Value::Bool(true) { on } else { off }))
}

pub fn read(_: &Ctx<'_>, doc: &Value) -> Vec<Found> {
    walk(doc, &|key, value| Some(vec![Found::new(key, option(&key[0], value))]))
}

fn option(name: &str, value: &Value) -> What {
    match (name, value.as_str()) {
        ("$schema", _) => already("it says how to read the file"),
        ("printWidth", _) => style("line-width", value.clone()),
        ("tabWidth", _) => style("indent-width", value.clone()),
        ("useTabs", _) => either("indent-style", value, "tab", "space"),
        ("semi", _) => either("semicolons", value, "always", "asNeeded"),
        ("singleQuote", _) => either("quote-style", value, "single", "double"),
        ("jsxSingleQuote", _) => either("jsx-quote-style", value, "single", "double"),
        ("bracketSpacing", _) => style("bracket-spacing", value.clone()),
        ("bracketSameLine" | "jsxBracketSameLine", _) => style("bracket-same-line", value.clone()),
        ("trailingComma", Some("none" | "es5" | "all")) => style("trailing-commas", value.clone()),
        ("quoteProps", Some("as-needed")) => style("quote-properties", json!("asNeeded")),
        ("quoteProps", Some("preserve")) => style("quote-properties", json!("preserve")),
        ("arrowParens", Some("always")) => style("arrow-parentheses", json!("always")),
        ("arrowParens", Some("avoid")) => style("arrow-parentheses", json!("asNeeded")),
        ("endOfLine", Some("lf" | "crlf" | "cr" | "auto")) => style("line-ending", value.clone()),
        ("overrides", _) => not_carried("tangle has one style per repository, not one per path"),
        ("plugins", _) => not_carried("Biome runs no Prettier plugins"),
        _ => not_carried(FORMAT_ONLY),
    }
}

/// What Prettier does unasked where Biome differs, given its major version; not carried unless
/// its config is `known`, as that may say otherwise.
pub fn defaults(major: Option<u64>, known: bool) -> Vec<Found> {
    let mut out = vec![("useTabs", style("indent-style", json!("space")))];
    match major {
        Some(1) => {
            out.push(("trailingComma", style("trailing-commas", json!("none"))));
            out.push(("arrowParens", style("arrow-parentheses", json!("asNeeded"))));
        }
        Some(2) => out.push(("trailingComma", style("trailing-commas", json!("es5")))),
        _ => {}
    }
    let unknown = "Prettier's config was not read and may say otherwise: write its style to [external.biome.format]";
    out.into_iter()
        .map(|(option, what)| {
            let what = if known { what } else { not_carried(unknown) };
            Found::item(&[], &format!("Prettier's default {option}"), what)
        })
        .collect()
}
