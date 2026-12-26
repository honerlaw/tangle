//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for JavaScript and TypeScript files.

use super::found::{Found, What, not_carried};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The settings that matter to a formatter. A later section wins over an earlier one.
pub fn read(text: &str) -> Vec<Found> {
    let mut section: Option<String> = None;
    let mut settings: BTreeMap<String, (String, String)> = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = is_script(name).then(|| name.to_string());
        } else if let (Some(name), Some((key, value))) = (&section, line.split_once('='))
            && !line.starts_with(['#', ';'])
        {
            settings.insert(key.trim().to_lowercase(), (name.clone(), value.trim().to_lowercase()));
        }
    }
    let sized = |k: &str| settings.get(k).is_some_and(|(_, v)| v.parse::<u64>().is_ok());
    let tabs = settings.get("indent_style").is_some_and(|(_, v)| v == "tab");
    // A tab is `tab_width` wide, and `indent_size` when nothing says.
    let (width, other) = if (tabs && sized("tab_width")) || !sized("indent_size") {
        ("tab_width", "indent_size")
    } else {
        ("indent_size", "tab_width")
    };
    let unused = settings.get(other).map(|(section, _)| {
        let why = format!("`{width}` says how wide an indent is here");
        Found::new(&[section.clone(), other.to_string()], What::Kept(why))
    });
    [
        ("indent_style", "indent-style"),
        (width, "indent-width"),
        ("max_line_length", "line-width"),
        ("end_of_line", "line-ending"),
    ]
    .into_iter()
    .filter_map(|(key, option)| {
        let (section, value) = settings.get(key)?;
        let key = [section.clone(), key.to_string()];
        Some(Found::new(&key, style(option, value)))
    })
    .chain(unused)
    .collect()
}

fn style(option: &str, value: &str) -> What {
    let value: Value = match (option, value.parse::<u64>()) {
        ("indent-width" | "line-width", Ok(n)) => json!(n),
        ("indent-style", _) if ["tab", "space"].contains(&value) => json!(value),
        ("line-ending", _) if ["lf", "crlf", "cr"].contains(&value) => json!(value),
        _ => return not_carried("Biome's formatter has no such value"),
    };
    What::Fact {
        tool: "biome",
        at: vec!["format".into(), option.into()],
        value,
    }
}

/// Whether a section names scripts wherever they are (`*`, `*.ts`, `*.{js,ts}`).
fn is_script(section: &str) -> bool {
    let name = section.trim_start_matches("**/");
    !name.contains('/')
        && globset::Glob::new(name).is_ok_and(|g| {
            let g = g.compile_matcher();
            g.is_match("a.ts") || g.is_match("a.js")
        })
}
