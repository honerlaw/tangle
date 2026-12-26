//! One config with the bases it extends, settled into what the config says as a whole: the tools
//! merge a base beneath its child key by key.

use super::found::{EVERYWHERE, Found, What, not_carried};
use super::scope::take_all;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One file's settings.
#[derive(Default)]
pub struct Layer {
    pub source: PathBuf,
    /// The table it is inside a manifest (`tool.ruff`), or empty.
    pub table: String,
    pub found: Vec<Found>,
    /// Whether another chain reports this file, so here it only lends its values.
    pub lent: bool,
}

impl Layer {
    pub fn of(source: &Path) -> Layer {
        Layer {
            source: source.to_path_buf(),
            ..Layer::default()
        }
    }
}

const BASE_OFF: &str = "a base config's rule-offs are not imported, because each tool applies them to paths its own \
way: write a cited [[exemptions]] entry for the files you mean";

/// Keep one value per fact: the higher rank, then the layer nearest the config. A base turns no
/// rule off (the user's decision: `.minerva/work/2026-12-25-import-linter-configs`).
pub fn settle(mut layers: Vec<Layer>, dir: &str) -> Vec<Layer> {
    if let Some(own) = layers.first_mut() {
        off_everywhere(&mut own.found, dir);
    }
    for f in layers.iter_mut().skip(1).flat_map(|l| &mut l.found) {
        if matches!(f.what, What::Off { .. }) {
            f.what = not_carried(BASE_OFF);
        }
    }
    let best = winners(&layers);
    let all: BTreeMap<(usize, usize), What> = best
        .values()
        .map(|(_, l, n)| ((*l, *n), layers[*l].found[*n].what.clone()))
        .collect();
    let names: Vec<PathBuf> = layers.iter().map(|l| l.source.clone()).collect();
    for (l, layer) in layers.iter_mut().enumerate() {
        for (n, f) in layer.found.iter_mut().enumerate() {
            let winner = fact(f).and_then(|k| best.get(&k)).copied();
            // Sections of an `.editorconfig` that say the same are all imported.
            let same = |(_, wl, wn): &(u8, usize, usize)| *wl == l && all[&(l, *wn)] == f.what;
            let sections = layer.source == Path::new(".editorconfig");
            let beaten = winner.filter(|w| (w.1, w.2) != (l, n) && !(sections && same(w)));
            if let Some((_, wl, _)) = beaten {
                f.what = What::Kept(if wl == l {
                    "another key of this file wins over it".to_string()
                } else {
                    format!("{} sets it for these files", names[wl].display())
                });
            }
        }
    }
    layers
}

/// A rule that several entries of one config turn off for some files each, and together for all,
/// is off everywhere.
fn off_everywhere(found: &mut [Found], dir: &str) {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in found.iter() {
        if let What::Off { rule, globs, .. } = &f.what {
            all.entry(rule.clone()).or_default().extend(globs.clone());
        }
    }
    all.retain(|rule, globs| take_all(globs, dir, rule.starts_with("biome/"), false));
    for f in found {
        if matches!(&f.what, What::Off { rule, .. } if all.contains_key(rule)) {
            f.what = not_carried(EVERYWHERE);
        }
    }
}

type Key = (&'static str, Vec<String>);

fn fact(found: &Found) -> Option<Key> {
    match &found.what {
        What::Fact { tool, at, .. } => Some((tool, at.clone())),
        _ => None,
    }
}

/// The rank, layer and place of the setting that wins each fact.
fn winners(layers: &[Layer]) -> BTreeMap<Key, (u8, usize, usize)> {
    let mut best = BTreeMap::new();
    for (l, layer) in layers.iter().enumerate() {
        for (n, f) in layer.found.iter().enumerate() {
            let Some(key) = fact(f) else { continue };
            let held = best.entry(key).or_insert((f.rank, l, n));
            if f.rank > held.0 {
                *held = (f.rank, l, n);
            }
        }
    }
    best
}
