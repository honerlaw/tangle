//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::found::{Found, What, already, not_carried};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The formatter that reads it. Biome takes only `indent_size` for a width, and no quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Biome,
    Prettier,
}

/// One setting's section and value.
type Settings = BTreeMap<String, (String, String)>;

/// The settings that matter to `reader`, for files of the extension `script`: tangle has one
/// style, so it is that of the kind of script the repository has most of. A later section wins
/// over an earlier one.
pub fn read(text: &str, script: &str, reader: Reader) -> Vec<Found> {
    let mut section = String::new();
    let mut settings = Settings::new();
    let mut others = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
        } else if let Some((key, value)) = line.split_once('=')
            && !line.starts_with(['#', ';'])
            && names_scripts(&section)
        {
            let key = key.trim().to_lowercase();
            if names(&section, script) {
                settings.insert(key, (section.clone(), value.trim().to_lowercase()));
            } else if option(&key, reader).is_some() {
                let why = format!("tangle has one style, and most scripts here are `.{script}`");
                others.push(Found::new(&[section.clone(), key], not_carried(&why)));
            }
        }
    }
    let width = width(&settings, reader);
    let mut out: Vec<Found> = settings
        .iter()
        .filter_map(|(key, (section, value))| {
            let option = option(key, reader)?;
            let what = if reader == Reader::Prettier && key == "indent_size" && value == "tab" {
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
            };
            Some(Found::new(&[section.clone(), key.clone()], what))
        })
        .collect();
    out.extend(others);
    out
}

/// Which key says how wide an indent is. Prettier takes `indent_size` only for spaces, or when
/// `tab_width`, which otherwise follows it, is not there.
fn width(settings: &Settings, reader: Reader) -> &'static str {
    let sized = |k: &str| settings.get(k).is_some_and(|(_, v)| v.parse::<u64>().is_ok());
    let spaces = settings.get("indent_style").is_some_and(|(_, v)| v == "space");
    if reader == Reader::Prettier && sized("tab_width") && !(spaces && sized("indent_size")) {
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
        "tab_width" if reader == Reader::Prettier => "indent-width",
        "quote_type" if reader == Reader::Prettier => "quote-style",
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

/// Whether a section names files of an extension wherever they are (`*`, `*.ts`, `*.{js,ts}`).
fn names(section: &str, extension: &str) -> bool {
    let name = section.trim_start_matches("**/");
    let glob = globset::Glob::new(name);
    !name.contains('/') && glob.is_ok_and(|g| g.compile_matcher().is_match(format!("a.{extension}")))
}

fn names_scripts(section: &str) -> bool {
    crate::biome::EXTENSIONS.iter().any(|e| names(section, e))
}
