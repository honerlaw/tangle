//! Prettier's options as Biome's: Biome formats JavaScript and TypeScript in its place.

use super::ctx::Ctx;
use super::effect::Style;
use super::found::{Found, What, already, not_carried};
use super::version::Version;
use super::walk::walk;
use serde_json::{Value, json};

const OWN_ENDINGS: &str = "Biome gives every file the same line endings, `lf` unless `line-ending` says otherwise";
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
        ("quoteProps", _) => not_carried("Biome's formatter has no such value"),
        ("arrowParens", Some("always")) => style("arrow-parentheses", json!("always")),
        ("arrowParens", Some("avoid")) => style("arrow-parentheses", json!("asNeeded")),
        ("endOfLine", Some("lf" | "crlf" | "cr")) => style("line-ending", value.clone()),
        ("endOfLine", Some("auto")) => not_carried(OWN_ENDINGS),
        ("overrides", _) => not_carried("tangle has one style per repository, not one per path"),
        ("singleAttributePerLine" | "objectWrap" | "experimentalOperatorPosition", _) => {
            not_carried("tangle has no setting for it")
        }
        ("plugins", _) => not_carried("Biome runs no Prettier plugins"),
        _ => not_carried(FORMAT_ONLY),
    }
}

/// Settles what depends on the version: `jsxBracketSameLine` became `bracketSameLine` in 2.4.
pub fn of_version(found: &mut [Found], version: Version) {
    let (gone, why) = if version < (2, 4) {
        ("bracketSameLine", "Prettier has no such option before 2.4")
    } else {
        (
            "jsxBracketSameLine",
            "Prettier ignores it since 2.4, for `bracketSameLine`",
        )
    };
    for f in found.iter_mut().filter(|f| f.key.last().is_some_and(|k| k == gone)) {
        f.what = already(why);
    }
}

/// Whether a setting is about line endings.
pub fn says_endings(found: &Found) -> bool {
    let of = |k: &str| ["endOfLine", "end_of_line"].contains(&k) || k == "Prettier's default endOfLine";
    found.key.last().or(found.item.as_ref()).is_some_and(|k| of(k))
}

/// A default is not the style where nested `.editorconfig`s give most scripts another.
pub fn unless_nested(defaults: &mut [Found], nested: &Style) {
    let why = "nested `.editorconfig`s say otherwise for most scripts: write their style to [external.biome.format]";
    for f in defaults {
        let other = match &f.what {
            What::Fact { at, value, .. } => at.last().and_then(|o| nested.get(o)).is_some_and(|v| v != value),
            _ => says_endings(f) && nested.get("line-ending").is_some_and(|v| v != "auto"),
        };
        if other {
            f.what = not_carried(why);
        }
    }
}

/// What Prettier does unasked where Biome differs, given its major version.
pub fn defaults(major: u64) -> Vec<Found> {
    let mut out = vec![("useTabs", style("indent-style", json!("space")))];
    match major {
        1 => {
            out.push(("trailingComma", style("trailing-commas", json!("none"))));
            out.push(("arrowParens", style("arrow-parentheses", json!("asNeeded"))));
            out.push(("endOfLine", not_carried(OWN_ENDINGS)));
        }
        2 => out.push(("trailingComma", style("trailing-commas", json!("es5")))),
        _ => {}
    }
    out.into_iter()
        .map(|(option, what)| Found::item(&[], &format!("Prettier's default {option}"), what))
        .collect()
}
