//! The style each script has by its formatter, and the one most of them have.

use super::effect::{Place, Settings, Style, plain, style_of, unasked};
use super::found::What;
use super::keys::{Reader, option};
use super::sections::Section;
use super::voters::Script;
use std::collections::BTreeMap;

/// Scripts of which the `.editorconfig`s say the same.
pub struct Alike {
    scripts: usize,
    /// What the root one says.
    pub own: Settings,
    /// That, with what nested ones say over it.
    pub merged: Settings,
    /// What the root one says twice: the settings that lose.
    pub lost: Vec<(Place, What)>,
    /// Every option the formatter's own config leaves open. Lines without a limit have no width.
    pub style: Style,
}

impl Alike {
    /// Whether theirs is `style`.
    pub fn have(&self, style: &Style) -> bool {
        let differs = |(option, value): (&String, _)| style.get(option).is_some_and(|v| v != value);
        !self.style.iter().any(differs)
    }
}

/// What an `.editorconfig` is read by.
#[derive(Clone, Copy)]
pub struct By<'a> {
    pub sections: &'a [Section],
    pub reader: Reader,
    /// What the formatter's own config says.
    pub config: &'a Style,
}

impl<'a> By<'a> {
    /// Whether the config outweighs what is said there. Prettier's always does; Biome's only `[*]`.
    pub fn outweighs(self, place: Place, option: &str) -> bool {
        self.config.contains_key(option) && !self.names_files(place)
    }

    /// Whether this is a section Biome puts before its own config.
    pub fn names_files(self, (section, _): Place) -> bool {
        self.reader == Reader::Biome && self.sections[section].name != "*"
    }

    fn alike(self, script: &Script<'_>, scripts: usize) -> Alike {
        let (own, lost) = self.resolved(script);
        let mut merged = if script.cut { Settings::new() } else { own.clone() };
        for (key, value) in &script.nested {
            merged.insert(key.clone(), (None, plain(key, value, self.reader)));
        }
        let of = |names: bool| {
            style_of(&merged, self.reader, |place| {
                place.is_some_and(|p| self.names_files(p)) == names
            })
        };
        let mut style = unasked(self.reader);
        style.extend(of(false));
        style.extend(self.config.clone());
        style.extend(of(true));
        if self.reader != Reader::Biome {
            style.retain(|option, _| !self.config.contains_key(option));
        }
        if merged.get("max_line_length").is_some_and(|(_, v)| v == "off") {
            style.remove("line-width");
        }
        Alike {
            scripts,
            own,
            merged,
            lost,
            style,
        }
    }

    /// The settings of one script, a later section's over an earlier one's; and those that lost.
    fn resolved(self, script: &Script<'_>) -> (Settings, Vec<(Place, What)>) {
        let mut settings = Settings::new();
        let mut lost = Vec::new();
        for (place, key, value) in self.said_of(script) {
            let held = settings.insert(key.to_string(), (Some(place), value));
            if let Some(earlier) = held.and_then(|(place, _)| place) {
                let first = earlier.0 > place.0;
                let why = if first {
                    "names files, which Biome puts first"
                } else {
                    "comes later"
                };
                let why = format!("`[{}]` {why}", self.sections[place.0].name);
                lost.push((earlier, What::Kept(why)));
            }
        }
        (settings, lost)
    }

    /// What is said of a script, the word that counts most last.
    fn said_of(self, script: &Script<'_>) -> Vec<(Place, &'a str, String)> {
        let named = self.sections.iter().enumerate().filter(|(_, s)| s.names(script.path));
        let pairs = named.flat_map(|(n, s)| s.pairs.iter().enumerate().map(move |(m, pair)| ((n, m), pair)));
        let read = pairs.filter(|(_, (key, _))| option(key, self.reader).is_some());
        let mut said: Vec<_> = read
            .map(|(place, (key, value))| {
                let value = plain(key, value, self.reader);
                let is_reset = value == "unset" && self.names_files(place);
                (place, key.as_str(), if is_reset { afresh(key).into() } else { value })
            })
            .collect();
        said.sort_by_key(|(place, ..)| self.names_files(*place));
        said
    }
}

/// What `unset` is to Biome in a section that names files: its default, whatever its config says.
fn afresh(key: &str) -> &'static str {
    match key {
        "indent_style" => "tab",
        "indent_size" => "2",
        _ => "lf",
    }
}

/// The scripts, those of which the same is said together; one named `a.ts` if there is none.
pub fn alike(by: By<'_>, scripts: &[Script<'_>]) -> Vec<Alike> {
    let unnamed = [Script::default()];
    let scripts = if scripts.is_empty() { &unnamed } else { scripts };
    let mut out: BTreeMap<_, (&Script<'_>, usize)> = BTreeMap::new();
    for script in scripts {
        let names: Vec<bool> = by.sections.iter().map(|s| s.names(script.path)).collect();
        out.entry((names, &script.nested, script.cut)).or_insert((script, 0)).1 += 1;
    }
    out.into_values().map(|(script, n)| by.alike(script, n)).collect()
}

/// The style most scripts have. Those whose lines have no limit go with any width.
pub fn most_common(alike: &[Alike]) -> Style {
    let mut votes: BTreeMap<String, (&Style, usize)> = BTreeMap::new();
    // A style with no width is one with a width too, if any script has that.
    let less = |a: &Alike| alike.iter().any(|b| b.style.len() > a.style.len() && b.have(&a.style));
    for a in alike.iter().filter(|a| !less(a)) {
        let scripts = alike.iter().filter(|b| b.have(&a.style)).map(|b| b.scripts).sum();
        votes.insert(format!("{:?}", a.style), (&a.style, scripts));
    }
    let most = votes.into_values().max_by_key(|(_, scripts)| *scripts);
    most.map(|(style, _)| style.clone()).unwrap_or_default()
}
