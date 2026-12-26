//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::found::{Found, What, already, not_carried};
use super::keys::{PRETTIER, Reader, option, parse};
use super::prettier;
use super::sections::Section;
use super::voters::Script;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// One setting's section and value.
type Settings = BTreeMap<String, (String, String)>;

/// What an `.editorconfig` comes to.
pub struct Reading {
    pub found: Vec<Found>,
    /// The formatter options that nested ones set for most scripts.
    pub nested: BTreeSet<&'static str>,
}

const NESTED: &str = "a nested `.editorconfig` says it for most scripts here";

/// The settings that matter to `reader`. tangle has one style, so it is the most common one of
/// `scripts`, in what the formatter's own `config` does not say.
pub fn read(text: &str, scripts: &[Script<'_>], reader: Reader, config: &[Found]) -> Reading {
    let parsed = parse(text, reader);
    let sections = parsed.as_deref().unwrap_or_default();
    let script = most_common(sections, scripts, reader, config);
    let (settings, mut found) = resolved(sections, &script, reader);
    if parsed.is_none() {
        let why = "a line of it is not `key = value` or `[section]`, for which the formatter ignores the file";
        found.push(Found::new(&[], not_carried(why)));
    }
    for section in sections {
        for (key, value) in &section.pairs {
            let why = match option(key, reader) {
                None if option(key, PRETTIER).is_some() => already("Biome does not read it"),
                Some(_) if !section.names(script.path) => elsewhere(section, scripts, || {
                    let same = settings.get(key).is_some_and(|(_, v)| *v == plain(value, reader));
                    same.then(|| effect(&settings, key, reader))?
                }),
                Some(option) if script.hides(option) => already(NESTED),
                _ => continue,
            };
            found.push(Found::new(&[section.name.clone(), key.clone()], why));
        }
    }
    found.extend(settings.iter().filter_map(|(key, (section, _))| {
        let what = effect(&settings, key, reader)?;
        // To Biome a section that names files beats its own config, which `[*]` is beneath.
        let beats = reader == Reader::Biome && section != "*";
        Some(Found {
            rank: if beats { u8::MAX } else { 0 },
            ..Found::new(&[section.clone(), key.clone()], what)
        })
    }));
    Reading {
        found,
        nested: script.nested,
    }
}

/// Why a setting is not of the style imported, whose own outcome for the same value is `same`.
fn elsewhere(section: &Section, scripts: &[Script<'_>], same: impl Fn() -> Option<What>) -> What {
    if !section.is_read() {
        not_carried("tangle does not read such a pattern")
    } else if !scripts.iter().any(|f| section.names(f.path)) {
        already("no script that takes its style from here is in this section")
    } else {
        match same() {
            Some(What::Fact { .. }) => already("it is the style imported"),
            Some(other) => other,
            None => not_carried("tangle has one style, and another is more common here"),
        }
    }
}

/// The settings of one script, a later section's over an earlier one's; and those that lost.
fn resolved(sections: &[Section], script: &Script<'_>, reader: Reader) -> (Settings, Vec<Found>) {
    let mut settings = Settings::new();
    let mut lost = Vec::new();
    for section in sections.iter().filter(|s| s.names(script.path)) {
        let read = |k: &str| option(k, reader).is_some_and(|o| !script.hides(o));
        for (key, value) in section.pairs.iter().filter(|(k, _)| read(k)) {
            let held = settings.insert(key.clone(), (section.name.clone(), plain(value, reader)));
            let later = What::Kept(format!("`[{}]` comes later", section.name));
            lost.extend(held.map(|(earlier, _)| Found::new(&[earlier, key.clone()], later)));
        }
    }
    (settings, lost)
}

/// A script with the style most have; one named `a.ts` if there is none.
fn most_common<'a>(sections: &[Section], scripts: &[Script<'a>], reader: Reader, config: &[Found]) -> Script<'a> {
    let mut alike: BTreeMap<BTreeSet<String>, Vec<&Script<'a>>> = BTreeMap::new();
    for script in scripts {
        let settings = resolved(sections, script, reader).0;
        // Only what comes to something: a key that is refused or outweighed is no style.
        let style = settings.keys().filter_map(|key| match effect(&settings, key, reader)? {
            What::Fact { at, value, .. } => (!says(config, at.last()?)).then(|| format!("{} {value}", at.join("."))),
            _ => None,
        });
        let nested = script
            .nested
            .iter()
            .filter(|o| !says(config, o))
            .map(ToString::to_string);
        alike.entry(style.chain(nested).collect()).or_default().push(script);
    }
    let most = alike.into_values().max_by_key(Vec::len);
    most.map_or_else(Script::default, |scripts| scripts[0].clone())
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
