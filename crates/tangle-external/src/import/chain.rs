//! One config with the bases it extends, settled into what the config says as a whole: the tools
//! merge a base beneath its child key by key.

use super::found::{Found, What, not_carried};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One file's settings.
pub struct Layer {
    pub source: PathBuf,
    pub found: Vec<Found>,
}

const BASE_OFF: &str = "a base config's rule-offs are not imported, because each tool applies them to paths its own \
way: write a cited [[exemptions]] entry for the files you mean";

/// Keep one value per fact: the higher rank, then the layer nearest the config. A base turns no
/// rule off (the user's decision: `.minerva/work/2026-12-25-import-linter-configs`).
pub fn settle(mut layers: Vec<Layer>) -> Vec<Layer> {
    for f in layers.iter_mut().skip(1).flat_map(|l| &mut l.found) {
        if matches!(f.what, What::Off { .. }) {
            f.what = not_carried(BASE_OFF);
        }
    }
    let best = winners(&layers);
    let names: Vec<PathBuf> = layers.iter().map(|l| l.source.clone()).collect();
    for (l, layer) in layers.iter_mut().enumerate() {
        for (n, f) in layer.found.iter_mut().enumerate() {
            let winner = fact(f).and_then(|k| best.get(&k)).copied();
            if let Some((_, wl, _)) = winner.filter(|(_, wl, wn)| (*wl, *wn) != (l, n)) {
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
