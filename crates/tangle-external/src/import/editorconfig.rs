//! The root `.editorconfig`, which Prettier reads beneath its own config and Biome does when
//! told to: its settings for the repository's scripts, as each of the two takes them.

use super::effect::{Place, Style, effect};
use super::found::{Found, What, already, not_carried};
use super::keys::{PRETTIER, Reader, option, parse};
use super::prettier;
use super::vote::{Alike, By, alike, most_common};
use super::voters::Script;
use std::collections::{BTreeMap, BTreeSet};

/// What an `.editorconfig` comes to.
pub struct Reading {
    pub found: Vec<Found>,
    /// The style most scripts have, where neither this one nor the config says it.
    pub open: Style,
}

const NESTED: &str = "nested `.editorconfig`s say otherwise for most scripts";
const SAID: &str = "Prettier's config says it for every file";

/// How much an outcome tells: where scripts differ, a setting has the outcome that tells most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Weight {
    Lost,
    Rarer,
    Refused,
    /// It is the style most have, but for others.
    Same,
    Stands,
}

/// The settings that matter to `reader`. tangle has one style, so it is the most common one of
/// `scripts`, in what the formatter's own `config` does not say.
pub fn read(text: &str, scripts: &[Script<'_>], reader: Reader, config: &Style) -> Reading {
    let parsed = parse(text, reader);
    let sections = parsed.as_deref().unwrap_or_default();
    let by = By {
        sections,
        reader,
        config,
    };
    let alike = alike(by, scripts);
    let style = most_common(&alike);
    let mut outcomes = outcomes(by, &alike, &style);
    let mut open = style;
    once(by, &mut outcomes, &mut open);
    let mut found = Vec::new();
    if parsed.is_none() {
        let why = "a line of it is not `key = value` or `[section]`, for which the formatter ignores the file";
        found.push(Found::new(&[], not_carried(why)));
    }
    for (n, section) in sections.iter().enumerate() {
        for (m, (key, _)) in section.pairs.iter().enumerate() {
            let what = match (option(key, reader), outcomes.remove(&(n, m))) {
                (None, _) if option(key, PRETTIER).is_some() => already("Biome does not read it"),
                (None, _) => continue,
                (_, Some((_, what))) => what,
                (Some(o), _) if reader != Reader::Biome && config.contains_key(o) => What::Kept(SAID.into()),
                _ if !section.is_read() => not_carried("tangle does not read such a pattern"),
                _ => already("no script that takes its style from here is in this section"),
            };
            found.push(Found {
                rank: if by.names_files((n, m)) { u8::MAX } else { 0 },
                ..Found::new(&[section.name.clone(), key.clone()], what)
            });
        }
    }
    Reading { found, open }
}

/// What becomes of each setting that names a script.
fn outcomes(by: By<'_>, alike: &[Alike], style: &Style) -> BTreeMap<Place, (Weight, What)> {
    let mut out: BTreeMap<Place, (Weight, What)> = BTreeMap::new();
    let mut offer = |place: Place, weight: Weight, what: What| {
        if out.get(&place).is_none_or(|(held, _)| *held < weight) {
            out.insert(place, (weight, what));
        }
    };
    for a in alike {
        for (place, what) in &a.lost {
            offer(*place, Weight::Lost, what.clone());
        }
        for (key, (place, _)) in &a.own {
            if let (Some(place), Some((weight, what))) = (*place, weigh(by, a, key, style)) {
                offer(place, weight, what);
            }
        }
    }
    out
}

/// What a setting comes to for some scripts, beside the style most have.
fn weigh(by: By<'_>, a: &Alike, key: &str, style: &Style) -> Option<(Weight, What)> {
    let alone = effect(&a.own, key, by.reader)?;
    let (place, value) = a.own.get(key)?;
    let place = (*place)?;
    let is_said = |option: &str| by.outweighs(place, option);
    if let What::Fact { at, .. } = &alone {
        let option = at.last()?;
        if is_said(option) {
            // Between two facts the layers decide; line endings left to each file are none.
            let ending = by.reader != Reader::Biome && option == "line-ending";
            return Some((Weight::Stands, if ending { What::Kept(SAID.into()) } else { alone }));
        }
        return Some(beside(a, alone, style));
    }
    // Of two keys for one option, this may be the one that counts once a nested file has its say.
    let still = a.merged.get(key).is_some_and(|(_, v)| v == value);
    let together = effect(&a.merged, key, by.reader).filter(|what| still && is_of(what, style));
    if let Some(what) = together {
        return Some(beside(a, what, style));
    }
    let refused = matches!(alone, What::NotCarried(_)) && is_said(option(key, by.reader)?);
    Some((Weight::Refused, if refused { What::Kept(SAID.into()) } else { alone }))
}

/// Whether a style has this value.
fn is_of(what: &What, style: &Style) -> bool {
    matches!(what, What::Fact { at, value, .. } if at.last().and_then(|o| style.get(o)) == Some(value))
}

/// A value of some scripts, beside the style most have.
fn beside(a: &Alike, what: What, style: &Style) -> (Weight, What) {
    match (is_of(&what, style), a.have(style)) {
        (true, true) => (Weight::Stands, what),
        (true, false) => (Weight::Same, what),
        (false, true) => (Weight::Refused, not_carried(NESTED)),
        (false, false) => {
            let why = "tangle has one style, and another is more common here";
            (Weight::Rarer, not_carried(why))
        }
    }
}

/// Imports each option once, from the setting that tells most, and leaves the others `open`.
fn once(by: By<'_>, outcomes: &mut BTreeMap<Place, (Weight, What)>, open: &mut Style) {
    let mut taken = BTreeSet::new();
    for weight in [Weight::Stands, Weight::Same] {
        for (place, (_, what)) in outcomes.iter_mut().filter(|(_, (w, _))| *w == weight) {
            let What::Fact { at, .. } = &*what else { continue };
            let Some(option) = at.last().filter(|o| !by.outweighs(*place, o)).cloned() else {
                continue;
            };
            open.remove(&option);
            if !taken.insert(option) {
                *what = already("it is the style imported");
            }
        }
    }
}

/// What a formatter's config says, given the weightiest setting last.
pub fn said<'a>(config: impl IntoIterator<Item = &'a Found>) -> Style {
    let mut out = Style::new();
    for f in config {
        match &f.what {
            What::Fact { at, value, .. } => out.extend(at.last().map(|o| (o.clone(), value.clone()))),
            _ if prettier::says_endings(f) => {
                out.insert("line-ending".into(), "auto".into());
            }
            _ => {}
        }
    }
    out
}
