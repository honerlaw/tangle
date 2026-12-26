//! What the settings of an `.editorconfig` come to together, as each formatter takes them.

use super::found::{What, already, not_carried};
use super::keys::{Reader, option};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One setting's section and value.
pub type Settings = BTreeMap<String, (String, String)>;

/// The formatter options they come to.
pub type Style = BTreeMap<String, Value>;

/// What a formatter does where nothing says otherwise.
pub fn unasked(reader: Reader) -> Style {
    let (indent, ending) = match reader {
        Reader::Biome => ("tab", "lf"),
        Reader::Prettier { major: 1 } => ("space", "auto"),
        Reader::Prettier { .. } => ("space", "lf"),
    };
    let options = [
        ("indent-style", json!(indent)),
        ("indent-width", json!(2)),
        ("line-width", json!(80)),
        ("quote-style", json!("double")),
        ("line-ending", json!(ending)),
    ];
    options.map(|(option, value)| (option.to_string(), value)).into()
}

/// Only what comes to something: a key that is refused or outweighed is no style.
pub fn style_of(settings: &Settings, reader: Reader) -> Style {
    let facts = settings.keys().filter_map(|key| match effect(settings, key, reader)? {
        What::Fact { at, value, .. } => Some((at.last()?.clone(), value)),
        _ => None,
    });
    facts.collect()
}

/// A value as Prettier takes it: quotes around a word are none, and around a number make it no
/// number. Only the name of a quote is told apart by its case.
pub fn plain(key: &str, value: &str, reader: Reader) -> String {
    let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    let word = quoted.filter(|v| reader != Reader::Biome && v.parse::<u64>().is_err());
    let word = word.unwrap_or(value);
    let lower = word.to_lowercase();
    if key == "quote_type" && lower != "unset" {
        word.to_string()
    } else {
        lower
    }
}

/// What a setting comes to beside the others.
pub fn effect(settings: &Settings, key: &str, reader: Reader) -> Option<What> {
    let (_, value) = settings.get(key)?;
    let option = option(key, reader)?;
    if key == "indent_size" && value == "tab" {
        return Some(sized_by_tabs(settings, reader));
    }
    let width = width(settings, reader);
    Some(if option == "indent-width" && key != width {
        What::Kept(format!("`{width}` says how wide an indent is here"))
    } else {
        style(option, value)
    })
}

/// `indent_size = tab`: four wide to Biome; to Prettier a wish for tabs, unless another key
/// says what an indent is.
fn sized_by_tabs(settings: &Settings, reader: Reader) -> What {
    if reader == Reader::Biome {
        return style("indent-width", "4");
    }
    // An `indent_style` that is unset is not there; a `tab_width` that is still counts.
    let there = |k: &&str| settings.get(*k).is_some_and(|(_, v)| *k == "tab_width" || v != "unset");
    let other = ["indent_style", "tab_width"].into_iter().find(there);
    other.map_or_else(
        || style("indent-style", "tab"),
        |k| What::Kept(format!("`{k}` says what an indent is here")),
    )
}

/// Which key says how wide an indent is. Prettier takes `indent_size` only for spaces, or when
/// `tab_width`, which otherwise follows it, is not there.
fn width(settings: &Settings, reader: Reader) -> &'static str {
    let sized = |k: &str| settings.get(k).is_some_and(|(_, v)| v.parse::<u64>().is_ok());
    let spaces = settings.get("indent_style").is_some_and(|(_, v)| v == "space");
    if reader != Reader::Biome && sized("tab_width") && !(spaces && sized("indent_size")) {
        "tab_width"
    } else {
        "indent_size"
    }
}

fn style(option: &str, value: &str) -> What {
    let value: Value = match (option, value.parse::<u64>()) {
        (_, _) if value == "unset" => return already("it is unset"),
        ("indent-width" | "line-width", Ok(n)) => json!(n),
        ("indent-style", _) if ["tab", "space"].contains(&value) => json!(value),
        ("quote-style", _) if ["single", "double"].contains(&value) => json!(value),
        ("line-ending", _) if ["lf", "crlf", "cr"].contains(&value) => json!(value),
        ("line-width", _) => return not_carried("Biome's lines always have a limit, of 320 at most"),
        _ => return not_carried("Biome's formatter has no such value"),
    };
    What::Fact {
        tool: "biome",
        at: vec!["format".into(), option.into()],
        value,
    }
}
