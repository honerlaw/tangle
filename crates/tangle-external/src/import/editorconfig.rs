//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::found::{Found, What, already, not_carried};
use super::prettier;
use super::sections::{self, Section};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The formatter that reads it. Biome takes only `indent_size` for a width, and no quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Biome,
    Prettier { major: u64 },
}

/// Any version: they take the same keys.
const PRETTIER: Reader = Reader::Prettier { major: 3 };

/// One setting's section and value.
type Settings = BTreeMap<String, (String, String)>;

/// The settings that matter to `reader`. tangle has one style, so it is the most common one of
/// `scripts`, in what the formatter's own `config` does not say.
pub fn read(text: &str, scripts: &[&Path], reader: Reader, config: &[Found]) -> Vec<Found> {
    let sections = match reader {
        Reader::Prettier { major: 1 | 2 } => Some(sections::lenient(text)),
        Reader::Prettier { .. } => sections::strict(text),
        Reader::Biome => sections::biome(text),
    };
    let Some(sections) = sections else {
        let why = "a line of it is not `key = value` or `[section]`, for which the formatter ignores the file";
        return vec![Found::new(&[], not_carried(why))];
    };
    let script = most_common(&sections, scripts, reader, config);
    let (settings, mut out) = resolved(&sections, script, reader);
    for section in sections.iter().filter(|s| !s.names(script)) {
        for (key, value) in section.pairs.iter().filter(|(k, _)| option(k, reader).is_some()) {
            let same = settings.get(key).is_some_and(|(_, v)| *v == plain(value, reader));
            let why = if !section.is_read() {
                not_carried("tangle does not read such a pattern")
            } else if !scripts.iter().any(|f| section.names(f)) {
                already("no script that takes its style from here is in this section")
            } else if same {
                match effect(&settings, key, reader) {
                    Some(What::Fact { .. }) | None => already("it is the style imported"),
                    Some(other) => other,
                }
            } else {
                not_carried("tangle has one style, and another is more common here")
            };
            out.push(Found::new(&[section.name.clone(), key.clone()], why));
        }
    }
    let effective = settings.iter().filter_map(|(key, (section, _))| {
        let what = effect(&settings, key, reader)?;
        // To Biome a section that names files beats its own config, which `[*]` is beneath.
        let beats = reader == Reader::Biome && section != "*";
        Some(Found {
            rank: if beats { u8::MAX } else { 0 },
            ..Found::new(&[section.clone(), key.clone()], what)
        })
    });
    effective.chain(out).collect()
}

/// The settings of one file, a later section's over an earlier one's; and those that lost.
fn resolved(sections: &[Section], file: &Path, reader: Reader) -> (Settings, Vec<Found>) {
    let mut settings = Settings::new();
    let mut lost = Vec::new();
    for section in sections.iter().filter(|s| s.names(file)) {
        for (key, value) in section.pairs.iter().filter(|(k, _)| option(k, reader).is_some()) {
            let held = settings.insert(key.clone(), (section.name.clone(), plain(value, reader)));
            let later = What::Kept(format!("`[{}]` comes later", section.name));
            lost.extend(held.map(|(earlier, _)| Found::new(&[earlier, key.clone()], later)));
        }
    }
    (settings, lost)
}

/// A script with the style most have; one named `a.ts` if there is none.
fn most_common<'a>(sections: &[Section], scripts: &[&'a Path], reader: Reader, config: &[Found]) -> &'a Path {
    let mut alike: BTreeMap<Vec<String>, Vec<&'a Path>> = BTreeMap::new();
    for f in scripts {
        let settings = resolved(sections, f, reader).0;
        // Only what comes to something: a key that is refused or outweighed is no style.
        let style = settings.keys().filter_map(|key| match effect(&settings, key, reader)? {
            What::Fact { at, value, .. } => (!says(config, at.last()?)).then(|| format!("{} {value}", at.join("."))),
            _ => None,
        });
        let mut style: Vec<String> = style.collect();
        style.sort();
        alike.entry(style).or_default().push(f);
    }
    let most = alike.into_values().max_by_key(Vec::len);
    most.map_or(Path::new("a.ts"), |files| files[0])
}

/// What the config above it says already stands, whichever section says otherwise.
pub fn under(found: &mut [Found], config: &[Found]) {
    for f in found {
        let said = f
            .key
            .last()
            .and_then(|k| option(k, PRETTIER))
            .is_some_and(|o| says(config, o));
        // Between two facts the layers decide; line endings left to each file are none.
        let stands = match f.what {
            What::NotCarried(_) => said,
            What::Fact { .. } => prettier::says_endings(f) && config.iter().any(prettier::says_endings),
            _ => false,
        };
        if stands {
            f.what = What::Kept("Prettier's config says it for every file".into());
        }
    }
}

/// Whether a config sets one of the formatter's options.
fn says(config: &[Found], option: &str) -> bool {
    let sets = |f: &Found| matches!(&f.what, What::Fact { at, .. } if at.last().is_some_and(|k| k == option));
    config
        .iter()
        .any(|f| sets(f) || (option == "line-ending" && prettier::says_endings(f)))
}

/// Whether Prettier takes the style of `scripts`, given from the nested `.editorconfig`, from it
/// and not the root one: it is a root of its own, or sets for them what the other does.
pub fn replaces(nested: &str, root: &str, scripts: &[&Path]) -> bool {
    let options = |sections: &[Section], all: bool| -> BTreeSet<&'static str> {
        let theirs = sections.iter().filter(|s| all || scripts.iter().any(|f| s.names(f)));
        let keys = theirs.flat_map(|s| &s.pairs);
        keys.filter_map(|(k, _)| option(k, PRETTIER)).collect()
    };
    let is_root = |l: &str| l.to_lowercase().split_whitespace().collect::<String>() == "root=true";
    let own = options(&sections::lenient(nested), false);
    nested.lines().any(is_root) || !own.is_disjoint(&options(&sections::lenient(root), true))
}

/// A value as Prettier takes it: quotes around a word are none, and around a number make it no
/// number.
fn plain(value: &str, reader: Reader) -> String {
    let quoted = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    let word = quoted.filter(|v| reader != Reader::Biome && v.parse::<u64>().is_err());
    word.unwrap_or(value).to_lowercase()
}

/// What a setting comes to beside the others.
fn effect(settings: &Settings, key: &str, reader: Reader) -> Option<What> {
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
    let other = ["indent_style", "tab_width"]
        .into_iter()
        .find(|k| settings.contains_key(*k));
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
