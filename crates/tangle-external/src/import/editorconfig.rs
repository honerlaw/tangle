//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::found::{Found, What, already, not_carried};
use super::sections::{self, Section};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// The formatter that reads it. Biome takes only `indent_size` for a width, and no quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Biome,
    Prettier { major: u64 },
}

/// One setting's section and value.
type Settings = BTreeMap<String, (String, String)>;

/// The settings that matter to `reader`. tangle has one style, so it is that of most of `scripts`.
pub fn read(text: &str, scripts: &[&Path], reader: Reader) -> Vec<Found> {
    let sections = match reader {
        Reader::Prettier { major: 1 | 2 } => Some(sections::lenient(text)),
        _ => sections::strict(text),
    };
    let Some(sections) = sections else {
        let why = "a line of it is not `key = value` or `[section]`, for which the formatter ignores the file";
        return vec![Found::new(&[], not_carried(why))];
    };
    let mut settings = Settings::new();
    let mut out = Vec::new();
    for (section, applies) in sections.iter().zip(applied(&sections, scripts)) {
        let pairs = section.pairs.iter().filter(|(k, _)| option(k, reader).is_some());
        if applies {
            for (key, value) in pairs {
                let held = settings.insert(key.clone(), (section.name.clone(), plain(value, reader)));
                let later = What::Kept(format!("`[{}]` comes later", section.name));
                out.extend(held.map(|(earlier, _)| Found::new(&[earlier, key.clone()], later)));
            }
        } else {
            out.extend(
                pairs.map(|(key, _)| Found::new(&[section.name.clone(), key.clone()], elsewhere(section, scripts))),
            );
        }
    }
    let effective = settings.iter().filter_map(|(key, (section, _))| {
        let what = effect(&settings, key, reader)?;
        Some(Found::new(&[section.clone(), key.clone()], what))
    });
    effective.chain(out).collect()
}

/// Why a section's settings are not those of most scripts.
fn elsewhere(section: &Section, scripts: &[&Path]) -> What {
    if scripts.iter().any(|f| section.names(f)) {
        not_carried("tangle has one style, and most scripts here are not in this section")
    } else {
        already("no script here is in this section")
    }
}

/// Which sections name the scripts that most have in common; those of one named `a.ts` if none.
fn applied(sections: &[Section], scripts: &[&Path]) -> Vec<bool> {
    let of = |f: &Path| -> Vec<bool> { sections.iter().map(|s| s.names(f)).collect() };
    let mut counts: BTreeMap<Vec<bool>, usize> = BTreeMap::new();
    for f in scripts {
        *counts.entry(of(f)).or_default() += 1;
    }
    let most = counts.into_iter().max_by_key(|(_, n)| *n);
    most.map_or_else(|| of(Path::new("a.ts")), |(applied, _)| applied)
}

/// A value as Prettier takes it, without quotes around it.
fn plain(value: &str, reader: Reader) -> String {
    let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    let value = quoted.filter(|_| reader != Reader::Biome).unwrap_or(value);
    value.to_lowercase()
}

/// What a setting comes to beside the others.
fn effect(settings: &Settings, key: &str, reader: Reader) -> Option<What> {
    let (_, value) = settings.get(key)?;
    let option = option(key, reader)?;
    let width = width(settings, reader);
    Some(if reader != Reader::Biome && key == "indent_size" && value == "tab" {
        // To Prettier that asks for tabs, unless `indent_style` says otherwise.
        if settings.contains_key("indent_style") {
            What::Kept("`indent_style` says what an indent is here".into())
        } else {
            style("indent-style", value)
        }
    } else if option == "indent-width" && key != width {
        What::Kept(format!("`{width}` says how wide an indent is here"))
    } else {
        style(option, value)
    })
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

/// The formatter option a key sets.
fn option(key: &str, reader: Reader) -> Option<&'static str> {
    Some(match key {
        "indent_style" => "indent-style",
        "indent_size" => "indent-width",
        "tab_width" if reader != Reader::Biome => "indent-width",
        "quote_type" if reader != Reader::Biome => "quote-style",
        "max_line_length" => "line-width",
        "end_of_line" => "line-ending",
        _ => return None,
    })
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
