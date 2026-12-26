//! What the settings of an `.editorconfig` come to together, as each formatter takes them.

use super::found::{What, already, not_carried};
use super::keys::{Reader, option};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Where the root file says something: which section, and which of its settings.
pub type Place = (usize, usize);

/// One setting's place, if it is the root file's, and its value.
pub type Settings = BTreeMap<String, (Option<Place>, String)>;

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

/// Only what comes to something, of the keys `of` picks: one that is refused or outweighed is no
/// style.
pub fn style_of(settings: &Settings, reader: Reader, of: impl Fn(Option<Place>) -> bool) -> Style {
    let picked = settings.iter().filter(|(_, (place, _))| of(*place));
    let facts = picked.filter_map(|(key, _)| match effect(settings, key, reader)? {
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
    let tabs = sized_by_tabs(settings, reader);
    Some(match (key, option(key, reader)?) {
        ("indent_size", _) if value == "tab" && reader == Reader::Biome => style("indent-width", "4", reader),
        ("indent_size", _) if value == "tab" && tabs => style("indent-style", "tab", reader),
        ("indent_size", _) if value == "tab" => What::Kept("another key says what an indent is here".into()),
        ("indent_style", _) if value == "space" && tabs => {
            What::Kept("`indent_size` says what an indent is here".into())
        }
        (_, "indent-width") if key != width(settings, reader) => {
            What::Kept(format!("`{}` says how wide an indent is here", width(settings, reader)))
        }
        (_, option) => style(option, value, reader),
    })
}

/// Whether `indent_size = tab` asks for tabs. To Prettier it does where no `tab_width` stands in for
/// it and `indent_style` has not said so; 3 lets a wish for spaces win.
fn sized_by_tabs(settings: &Settings, reader: Reader) -> bool {
    let is = |k: &str, value: &str| settings.get(k).is_some_and(|(_, v)| v == value);
    let spaces = is("indent_style", "space") && !reader.is_old();
    let said = spaces || is("indent_style", "tab") || settings.contains_key("tab_width");
    reader != Reader::Biome && is("indent_size", "tab") && !said
}

/// Which key says how wide an indent is. Prettier takes `indent_size` for spaces, or where there is
/// no `tab_width`, which one that is `unset` or no number still is.
fn width(settings: &Settings, reader: Reader) -> &'static str {
    let sized = settings
        .get("indent_size")
        .is_some_and(|(_, v)| number(v).is_some_and(|n| n > 0));
    let spaces = settings.get("indent_style").is_some_and(|(_, v)| v == "space");
    if reader != Reader::Biome && settings.contains_key("tab_width") && !(spaces && sized) {
        "tab_width"
    } else {
        "indent_size"
    }
}

/// A number as JSON writes it, which is how Prettier reads one.
fn number(value: &str) -> Option<u64> {
    let bare = value.starts_with('+') || (value.len() > 1 && value.starts_with('0'));
    value.parse().ok().filter(|_| !bare)
}

fn style(option: &str, value: &str, reader: Reader) -> What {
    let value: Value = match (option, number(value)) {
        (_, _) if value == "unset" => return already("it is unset"),
        (_, Some(0)) if matches!(reader, Reader::Prettier { major: 3.. }) => {
            return already("Prettier passes over a width of 0");
        }
        ("indent-width" | "line-width", Some(n)) => json!(n),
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
