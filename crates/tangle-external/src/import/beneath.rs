//! What a formatter reads beneath its config, and does when it has none: the root
//! `.editorconfig`, and Prettier's defaults.

use super::chain::Layer;
use super::ctx::Repo;
use super::kinds::{Chain, KINDS, Sources};
use super::{biome, editorconfig, load, prettier};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Whether some Biome config formats, and the first of those that reads `.editorconfig`.
fn biome_formats(repo: &Repo<'_>, chains: &[Chain]) -> (bool, Option<usize>) {
    let mut formats = false;
    let mut takes = None;
    for (n, chain) in chains.iter().enumerate().filter(|(_, c)| c.kind.name == "biome") {
        let docs: Vec<Value> = chain
            .layers
            .iter()
            .filter_map(|l| load::file(repo.root, &l.source).ok())
            .collect();
        if biome::formats(&docs) {
            formats = true;
            if takes.is_none() && biome::uses_editorconfig(&docs) {
                takes = Some(n);
            }
        }
    }
    (formats, takes)
}

fn editorconfig(repo: &Repo<'_>) -> Option<Layer> {
    let rel = Path::new(".editorconfig");
    let text = repo.files.contains(rel).then(|| load::read(repo.root, rel).ok())??;
    Some(Layer {
        found: editorconfig::read(&text),
        ..Layer::of(rel)
    })
}

/// Adds them to the config of the formatter in use.
pub fn add(repo: &Repo<'_>, out: &mut Sources) {
    let (formats, takes) = biome_formats(repo, &out.chains);
    if formats {
        if let Some(n) = takes {
            out.chains[n].layers.extend(editorconfig(repo));
        }
        return;
    }
    let own = out.chains.iter().position(|c| c.kind.name == "prettier");
    let (source, major) = match (prettier_dependency(repo), own) {
        (Some(found), _) => found,
        (None, Some(n)) => (out.chains[n].layers[0].source.clone(), None),
        (None, None) => return,
    };
    let mut layers: Vec<Layer> = editorconfig(repo).into_iter().collect();
    layers.push(Layer {
        found: prettier::defaults(major),
        ..Layer::of(&source)
    });
    if let Some(n) = own {
        out.chains[n].layers.extend(layers);
    } else if let Some(kind) = KINDS.iter().find(|k| k.name == "prettier") {
        out.chains.push(Chain {
            kind,
            dir: String::new(),
            layers,
        });
    }
}

/// The `package.json` nearest the root that depends on Prettier, and the major version it asks for.
fn prettier_dependency(repo: &Repo<'_>) -> Option<(PathBuf, Option<u64>)> {
    let named = |f: &&&Path| f.file_name().is_some_and(|n| n == "package.json");
    let mut manifests: Vec<&&Path> = repo.files.iter().filter(named).collect();
    manifests.sort_by_key(|f| f.components().count());
    manifests.into_iter().find_map(|rel| {
        let doc = load::file(repo.root, rel).ok()?;
        let wanted = ["dependencies", "devDependencies"]
            .iter()
            .find_map(|s| doc[*s]["prettier"].as_str())?;
        let digits: String = wanted
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        Some((rel.to_path_buf(), digits.parse().ok()))
    })
}
