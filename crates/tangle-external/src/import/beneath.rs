//! What a formatter reads beneath its config, and does when it has none: the root
//! `.editorconfig`, and Prettier's defaults.
//!
//! Prettier formats a file by the nearest config above it, whatever Biome configs are elsewhere.
//! The style to import is the one of its home: the directory nearest the root that depends on it
//! or configures it.

use super::chain::Layer;
use super::ctx::Repo;
use super::editorconfig::{self, Reader};
use super::found::{Found, What, not_carried};
use super::kinds::{Chain, KINDS, Sources};
use super::version::Version;
use super::voters::Governed;
use super::{biome, load, named, prettier, version, voters};
use serde_json::Value;
use std::path::{Path, PathBuf};

const UNREAD: &str = "Prettier's config was not read and may say otherwise: write its style to [external.biome.format]";

/// Adds them to the config of the formatter in use.
pub fn add(repo: &Repo<'_>, out: &mut Sources) {
    outrank(repo, out);
    let takes = out.chains.iter().position(|c| {
        let docs = documents(repo, c);
        c.kind.name == "biome" && biome::formats(&docs) && biome::uses_editorconfig(&docs)
    });
    if let Some(n) = takes {
        let governed = Governed {
            dir: &out.chains[n].dir,
            reader: Reader::Biome,
            includes: biome::includes(&documents(repo, &out.chains[n])),
            others: configured_beneath(&out.chains, "biome", &out.chains[n].dir),
        };
        let layer = editorconfig(repo, &governed, &[]);
        out.chains[n].layers.extend(layer);
    }
    let Some((home, source, version)) = home(repo, &out.chains) else {
        return;
    };
    for c in out.chains.iter_mut().filter(|c| c.kind.name == "prettier") {
        c.layers
            .iter_mut()
            .for_each(|l| prettier::of_version(&mut l.found, version));
    }
    let biome = nearest(&home, |dir| chain_in(&out.chains, "biome", dir));
    if biome.is_some_and(|n| biome::formats(&documents(repo, &out.chains[n]))) {
        return;
    }
    out.unread.extend(nested_editorconfigs(repo, &home));
    let own = nearest(&home, |dir| {
        let unread = unread_in(repo, dir).map(|_| None);
        chain_in(&out.chains, "prettier", dir).map(Some).or(unread)
    });
    let read = |n: &usize| out.chains[*n].layers[0].found.iter().all(|f| !f.key.is_empty());
    let known = own.is_none_or(|n| n.as_ref().is_some_and(read));
    let said: Vec<Found> = own
        .as_ref()
        .copied()
        .flatten()
        .map_or_else(Vec::new, |n| out.chains[n].layers[0].found.clone());
    let governed = Governed {
        dir: &home,
        reader: Reader::Prettier { major: version.0 },
        includes: Vec::new(),
        others: configured_beneath(&out.chains, "prettier", &home),
    };
    let mut beneath = editorconfig(repo, &governed, &said);
    if let Some(l) = &mut beneath {
        editorconfig::under(&mut l.found, &said);
    }
    let mut defaults = Layer {
        found: prettier::defaults(version.0),
        ..Layer::of(&source)
    };
    let sets = |f: &&Found| prettier::says_endings(f) && matches!(f.what, What::Fact { .. });
    let settled = beneath.iter().flat_map(|l| &l.found).find(sets).is_some() || said.iter().any(prettier::says_endings);
    defaults.found.retain(|d| !settled || !prettier::says_endings(d));
    if !known {
        let layers = beneath.iter_mut().chain([&mut defaults]);
        for f in layers
            .flat_map(|l| &mut l.found)
            .filter(|f| matches!(f.what, What::Fact { .. }))
        {
            f.what = not_carried(UNREAD);
        }
    }
    if let Some(l) = &mut beneath {
        l.lent = takes.is_some();
    }
    match own.flatten() {
        Some(n) => out.chains[n].layers.extend(beneath),
        None => out.chains.extend(beneath.and_then(|l| alone(String::new(), l))),
    }
    if !named::is_unread_prettier(&source) {
        out.chains.extend(alone(home, defaults));
    }
}

/// A chain of what no config of Prettier's says.
fn alone(dir: String, layer: Layer) -> Option<Chain> {
    let kind = KINDS.iter().find(|k| k.name == "prettier")?;
    Some(Chain {
        kind,
        dir,
        layers: vec![layer],
    })
}

/// Where Prettier is used, the file that shows it, and the newest version asked for.
fn home(repo: &Repo<'_>, chains: &[Chain]) -> Option<(String, PathBuf, Version)> {
    let depends = version::dependency(repo);
    let version = depends.as_ref().map_or(version::NEWEST, |(_, version)| *version);
    let unread = repo.files.iter().filter(|f| named::is_unread_prettier(f));
    let unread = unread.map(|f| (parent(f), f.to_path_buf()));
    let configured = chains.iter().filter(|c| c.kind.name == "prettier");
    let configs = configured.map(|c| (c.dir.clone(), c.layers[0].source.clone()));
    let manifest = depends.map(|(m, _)| (parent(&m), m));
    let all = manifest.into_iter().chain(configs).chain(unread);
    let (dir, source) = all.min_by_key(|(dir, _)| Path::new(dir).components().count())?;
    Some((dir, source, version))
}

fn parent(file: &Path) -> String {
    crate::tools::slash(file.parent().unwrap_or(Path::new("")))
}

/// What `find` gives for `dir` or the nearest directory above it.
fn nearest<T>(dir: &str, find: impl Fn(&str) -> Option<T>) -> Option<T> {
    Path::new(dir).ancestors().find_map(|a| find(&crate::tools::slash(a)))
}

/// The directories beneath `dir` with a config of the tool's own.
fn configured_beneath(chains: &[Chain], tool: &str, dir: &str) -> Vec<String> {
    let beneath = |c: &&Chain| c.kind.name == tool && c.dir != dir && Path::new(&c.dir).starts_with(dir);
    chains.iter().filter(beneath).map(|c| c.dir.clone()).collect()
}

fn chain_in(chains: &[Chain], tool: &str, dir: &str) -> Option<usize> {
    chains.iter().position(|c| c.kind.name == tool && c.dir == dir)
}

/// A Prettier config in `dir` that tangle does not read.
fn unread_in(repo: &Repo<'_>, dir: &str) -> Option<PathBuf> {
    let there = |f: &&&Path| named::is_unread_prettier(f) && f.parent() == Some(Path::new(dir));
    repo.files.iter().find(there).map(|f| f.to_path_buf())
}

/// Of two Prettier configs in one directory it reads one: those tangle does not read come
/// after all the others but `.prettierrc.toml`.
fn outrank(repo: &Repo<'_>, out: &mut Sources) {
    let mut kept = Vec::new();
    for c in std::mem::take(&mut out.chains) {
        let rival = unread_in(repo, &c.dir).filter(|_| c.kind.name == "prettier");
        let source = c.layers[0].source.clone();
        let says = |by: &Path| format!("prettier reads {} instead", by.display());
        match rival {
            Some(rival) if source.ends_with(".prettierrc.toml") => out.unread.push((source, says(&rival))),
            Some(rival) => {
                out.shadowed.insert(rival, says(&source));
                kept.push(c);
            }
            None => kept.push(c),
        }
    }
    out.chains = kept;
}

fn documents(repo: &Repo<'_>, chain: &Chain) -> Vec<Value> {
    let read = chain
        .layers
        .iter()
        .filter_map(|l| load::file(repo.root, &l.source).ok());
    read.collect()
}

fn editorconfig(repo: &Repo<'_>, of: &Governed<'_>, config: &[Found]) -> Option<Layer> {
    let rel = Path::new(".editorconfig");
    let text = repo.files.contains(rel).then(|| load::read(repo.root, rel).ok())??;
    let found: Vec<Found> = editorconfig::read(&text, &voters::scripts(repo, of, &text), of.reader, config);
    Some(Layer {
        found,
        ..Layer::of(rel)
    })
}

/// The others are named, where Prettier would read them.
fn nested_editorconfigs(repo: &Repo<'_>, home: &str) -> Vec<(PathBuf, String)> {
    let nested = |f: &&&Path| f.ends_with(".editorconfig") && f.parent() != Some(Path::new("")) && f.starts_with(home);
    let why =
        "tangle reads only the one at the root: write its style to [external.biome.format] if it is the one in use";
    repo.files
        .iter()
        .filter(nested)
        .map(|f| (f.to_path_buf(), why.to_string()))
        .collect()
}
