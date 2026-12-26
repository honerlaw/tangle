//! What a formatter reads beneath its config, and does when it has none: the root
//! `.editorconfig`, and Prettier's defaults.

use super::chain::Layer;
use super::ctx::Repo;
use super::kinds::{Chain, KINDS, Sources};
use super::{biome, editorconfig, load, named, prettier};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The documents of each Biome config that formats, with its place among the chains.
fn formatting(repo: &Repo<'_>, chains: &[Chain]) -> Vec<(usize, Vec<Value>)> {
    let biome = chains.iter().enumerate().filter(|(_, c)| c.kind.name == "biome");
    let docs = |c: &Chain| -> Vec<Value> {
        let read = c.layers.iter().filter_map(|l| load::file(repo.root, &l.source).ok());
        read.collect()
    };
    biome
        .map(|(n, c)| (n, docs(c)))
        .filter(|(_, docs)| biome::formats(docs))
        .collect()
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
    let biome = formatting(repo, &out.chains);
    let at_root = biome.iter().any(|(n, _)| out.chains[*n].dir.is_empty());
    let takes = biome
        .iter()
        .find(|(_, docs)| biome::uses_editorconfig(docs))
        .map(|(n, _)| *n);
    if let Some(n) = takes {
        out.chains[n].layers.extend(editorconfig(repo));
    }
    let own = out.chains.iter().position(|c| c.kind.name == "prettier");
    let (source, major) = match (prettier_dependency(repo), own) {
        (Some(found), _) => found,
        (None, Some(n)) => (out.chains[n].layers[0].source.clone(), None),
        (None, None) => return,
    };
    let home = own.map_or_else(
        || crate::tools::slash(source.parent().unwrap_or(Path::new(""))),
        |n| out.chains[n].dir.clone(),
    );
    // Prettier formats the root when no Biome config there does, whatever nested ones do.
    if at_root || (!biome.is_empty() && !home.is_empty()) {
        return;
    }
    let mut layers: Vec<Layer> = editorconfig(repo).into_iter().collect();
    for l in &mut layers {
        l.lent = takes.is_some();
    }
    let known = own.is_none_or(|n| out.chains[n].layers[0].found.iter().all(|f| !f.key.is_empty()))
        && !repo
            .files
            .iter()
            .any(|f| named::is_unread_prettier(f) && f.parent() == Some(Path::new(&home)));
    layers.push(Layer {
        found: prettier::defaults(major, known),
        ..Layer::of(&source)
    });
    if let Some(n) = own {
        out.chains[n].layers.extend(layers);
    } else if let Some(kind) = KINDS.iter().find(|k| k.name == "prettier") {
        out.chains.push(Chain {
            kind,
            dir: home,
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
