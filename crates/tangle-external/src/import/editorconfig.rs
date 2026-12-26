//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::effect::{Settings, Style, effect, plain, style_of, unasked};
use super::found::{Found, What, already, not_carried};
use super::keys::{PRETTIER, Reader, option, parse};
use super::prettier;
use super::sections::Section;
use super::voters::Script;
use std::collections::BTreeMap;
use std::path::Path;

/// What an `.editorconfig` comes to.
pub struct Reading {
    pub found: Vec<Found>,
    /// The style nested ones give most scripts, where it is not what this one or the config says.
    pub nested: Style,
}

const NESTED: &str = "nested `.editorconfig`s say otherwise for most scripts";

/// The settings that matter to `reader`. tangle has one style, so it is the most common one of
/// `scripts`, in what the formatter's own `config` does not say.
pub fn read(text: &str, scripts: &[Script<'_>], reader: Reader, config: &[Found]) -> Reading {
    let parsed = parse(text, reader);
    let sections = parsed.as_deref().unwrap_or_default();
    let script = most_common(sections, scripts, reader, config);
    let (settings, mut found) = resolved(sections, script.path, reader);
    let merged = merged(&settings, &script, reader);
    let outcome = |key: &str| outcome(key, &settings, &merged, reader, config);
    if parsed.is_none() {
        let why = "a line of it is not `key = value` or `[section]`, for which the formatter ignores the file";
        found.push(Found::new(&[], not_carried(why)));
    }
    for section in sections {
        for (key, value) in &section.pairs {
            let why = match option(key, reader) {
                None if option(key, PRETTIER).is_some() => already("Biome does not read it"),
                Some(_) if !section.names(script.path) => elsewhere(section, scripts, || {
                    let same = settings.get(key).is_some_and(|(_, v)| *v == plain(key, value, reader));
                    same.then(|| outcome(key))?
                }),
                _ => continue,
            };
            found.push(Found::new(&[section.name.clone(), key.clone()], why));
        }
    }
    let mut nested = style_of(&merged, reader);
    nested.retain(|option, _| !says(config, option));
    for (key, (section, _)) in &settings {
        let Some(what) = outcome(key) else { continue };
        if let What::Fact { at, .. } = &what {
            nested.retain(|option, _| at.last() != Some(option));
        }
        // To Biome a section that names files beats its own config, which `[*]` is beneath.
        let beats = reader == Reader::Biome && section != "*";
        found.push(Found {
            rank: if beats { u8::MAX } else { 0 },
            ..Found::new(&[section.clone(), key.clone()], what)
        });
    }
    Reading { found, nested }
}

/// What a setting comes to, unless what is nested changes it. Over what the config says neither
/// counts.
fn outcome(key: &str, settings: &Settings, merged: &Settings, reader: Reader, config: &[Found]) -> Option<What> {
    let alone = effect(settings, key, reader)?;
    let comes_to = match &alone {
        What::Fact { at, .. } => at.last()?.as_str(),
        _ => option(key, reader)?,
    };
    if says(config, comes_to) {
        return Some(alone);
    }
    let style = style_of(merged, reader);
    let stands = match &alone {
        What::Fact { at, value, .. } => at.last().and_then(|o| style.get(o)) == Some(value),
        _ => false,
    };
    if stands {
        return Some(alone);
    }
    // Of two keys for one option, the other may have been the one that counts.
    let same = merged.get(key).is_some_and(|(_, v)| *v == settings[key].1);
    let together = effect(merged, key, reader).filter(|_| same && !matches!(alone, What::Fact { .. }));
    Some(together.unwrap_or_else(|| not_carried(NESTED)))
}

/// The settings of a script with those of the nested ones over them.
fn merged(settings: &Settings, script: &Script<'_>, reader: Reader) -> Settings {
    let mut out = if script.cut { Settings::new() } else { settings.clone() };
    for (key, value) in &script.nested {
        out.insert(key.clone(), (String::new(), plain(key, value, reader)));
    }
    out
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
fn resolved(sections: &[Section], script: &Path, reader: Reader) -> (Settings, Vec<Found>) {
    let mut settings = Settings::new();
    let mut lost = Vec::new();
    for section in sections.iter().filter(|s| s.names(script)) {
        for (key, value) in section.pairs.iter().filter(|(k, _)| option(k, reader).is_some()) {
            let held = settings.insert(key.clone(), (section.name.clone(), plain(key, value, reader)));
            let later = What::Kept(format!("`[{}]` comes later", section.name));
            lost.extend(held.map(|(earlier, _)| Found::new(&[earlier, key.clone()], later)));
        }
    }
    (settings, lost)
}

/// A script with the style most have, by the fewest nested keys; one named `a.ts` if there is none.
fn most_common<'a>(sections: &[Section], scripts: &[Script<'a>], reader: Reader, config: &[Found]) -> Script<'a> {
    let mut alike: BTreeMap<Vec<String>, Vec<&Script<'a>>> = BTreeMap::new();
    for script in scripts {
        // To say what the formatter does unasked is no other style.
        let mut style = unasked(reader);
        style.extend(style_of(
            &merged(&resolved(sections, script.path, reader).0, script, reader),
            reader,
        ));
        let open = style.iter().filter(|(option, _)| !says(config, option));
        let open = open.map(|(option, value)| format!("{option} {value}"));
        alike.entry(open.collect()).or_default().push(script);
    }
    let most = alike.into_values().max_by_key(Vec::len).unwrap_or_default();
    let plainest = most.into_iter().min_by_key(|s| s.nested.len());
    plainest.cloned().unwrap_or_default()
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
