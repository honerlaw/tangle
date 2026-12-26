//! Finds each tool's configs the way the tool does: one live config per directory, with the
//! bases it extends.

use super::bases::{Doc, Live, context, with_bases};
use super::chain::{Layer, settle};
use super::ctx::Repo;
use super::found::{Found, not_carried};
use super::kinds::{Chain, KINDS, Kind, Sources};
use super::{beneath, biome, load};
use crate::owned::GENERATED;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub fn find(repo: &Repo<'_>) -> Sources {
    let mut out = Sources::default();
    for kind in KINDS {
        let before = out.unread.len();
        let live = live(repo, kind, &mut out);
        let mut chains: Vec<Vec<Doc>> = live
            .values()
            .map(|doc| with_bases(repo, kind, doc, &live, &mut out))
            .collect();
        chains.sort_by_key(|c| (depth(&c[0].dir), c[0].dir.clone()));
        let chains = on_their_own(repo, kind, &live, &chains, &out.blocked);
        let mut reported: BTreeSet<PathBuf> = chains.iter().map(|c| c[0].source.clone()).collect();
        // A shadowed config that another extends is read after all.
        let read: BTreeSet<&PathBuf> = chains.iter().flatten().map(|d| &d.source).collect();
        let mut n = 0;
        out.unread.retain(|(source, _)| {
            n += 1;
            n <= before || !read.contains(source)
        });
        for docs in &chains {
            out.chains.push(chain(repo, kind, docs, &mut reported, &out.failed));
        }
    }
    beneath::add(repo, &mut out);
    // What a nested directory's formatter does unasked gives way to what any config says.
    out.chains
        .sort_by_key(|c| (c.is_default() && !c.dir.is_empty(), depth(&c.dir), c.dir.clone()));
    for chain in &mut out.chains {
        chain.layers = settle(std::mem::take(&mut chain.layers), &chain.dir);
    }
    out
}

fn depth(dir: &str) -> usize {
    if dir.is_empty() { 0 } else { dir.split('/').count() }
}

/// The chains whose config speaks for files of its own. One that another extends and that governs
/// no file (`config/ruff.toml`) is only that config's base, whatever its name.
fn on_their_own(
    repo: &Repo<'_>,
    kind: &Kind,
    live: &Live,
    chains: &[Vec<Doc>],
    blocked: &[(&str, String)],
) -> Vec<Vec<Doc>> {
    let governed: BTreeSet<&str> = repo
        .files
        .iter()
        .filter(|f| f.extension().and_then(|e| e.to_str()).is_some_and(|e| lints(kind, e)))
        .filter_map(|f| {
            let mut above = f.ancestors().skip(1).map(crate::tools::slash);
            let dir = above.find(|d| live.contains_key(d) || blocked.iter().any(|(k, b)| *k == kind.name && b == d))?;
            live.get_key_value(&dir).map(|(d, _)| d.as_str())
        })
        .collect();
    let extended = |doc: &Doc, by: &[Vec<Doc>]| by.iter().any(|c| c[1..].iter().any(|b| b.source == doc.source));
    let alone = |c: &Vec<Doc>| c[0].dir.is_empty() || governed.contains(c[0].dir.as_str()) || !extended(&c[0], chains);
    let keep: Vec<bool> = chains.iter().map(alone).collect();
    let kept: Vec<Vec<Doc>> = chains
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(c, _)| c.clone())
        .collect();
    // Two that extend only each other are nobody's base.
    let stranded = |c: &Vec<Doc>| !extended(&c[0], &kept);
    let own = chains.iter().zip(keep).filter(|(c, k)| *k || stranded(c));
    own.map(|(c, _)| c.clone()).collect()
}

/// Whether a tool lints files of this extension; only Ruff's and Biome's configs extend others.
fn lints(kind: &Kind, extension: &str) -> bool {
    match kind.name {
        "biome" => crate::biome::EXTENSIONS.contains(&extension),
        _ => ["py", "pyi", "ipynb"].contains(&extension),
    }
}

/// The config each directory's tool reads. The others it has there are shadowed.
fn live(repo: &Repo<'_>, kind: &Kind, found: &mut Sources) -> Live {
    let mut out = Live::new();
    for (name, table) in kind.places {
        for rel in repo.files.iter().filter(|f| f.file_name().is_some_and(|n| n == *name)) {
            let Some(dir) = speaks_for(repo, kind, rel) else {
                continue;
            };
            let refused = match (load::section(repo.root, rel, table), out.get(&dir)) {
                (Ok(None), _) => continue,
                (Err(e), _) => {
                    found.blocked.push((kind.name, dir));
                    format!("{:#}", e.root_cause())
                }
                (Ok(Some(_)), Some(held)) => format!("{} reads {} instead", kind.name, held.source.display()),
                (Ok(Some(value)), None) => {
                    let doc = Doc {
                        source: rel.to_path_buf(),
                        dir: dir.clone(),
                        table: table.join("."),
                        value,
                    };
                    out.insert(dir, doc);
                    continue;
                }
            };
            found.unread.push((rel.to_path_buf(), refused));
        }
    }
    out
}

/// The directory a config of this name speaks for; `None` when it is not one to import.
fn speaks_for(repo: &Repo<'_>, kind: &Kind, rel: &Path) -> Option<String> {
    let dir = crate::tools::slash(rel.parent().unwrap_or(Path::new("")));
    if generated(repo.root, rel) {
        return None;
    }
    if kind.name == "actionlint" {
        // actionlint's lives in `.github` and speaks for the repository.
        return (dir == ".github").then(String::new);
    }
    Some(dir)
}

/// Whether `tangle sync` wrote the file.
fn generated(root: &Path, rel: &Path) -> bool {
    load::read(root, rel).is_ok_and(|t| t.lines().next().is_some_and(|l| l.contains(GENERATED)))
}

fn chain(
    repo: &Repo<'_>,
    kind: &'static Kind,
    docs: &[Doc],
    reported: &mut BTreeSet<PathBuf>,
    failed: &BTreeSet<PathBuf>,
) -> Chain {
    let values: Vec<Value> = docs.iter().map(|d| d.value.clone()).collect();
    let formats = kind.name != "biome" || biome::formats(&values);
    let layers = docs.iter().enumerate().map(|(n, d)| Layer {
        source: d.source.clone(),
        table: d.table.clone(),
        lent: n > 0 && !reported.insert(d.source.clone()),
        found: if d.value.is_object() {
            (kind.read)(&context(repo, &d.dir, formats, failed), &d.value)
        } else {
            let why = "it names a shared config, which tangle does not read";
            vec![Found::new(&[], not_carried(why))]
        },
    });
    Chain {
        kind,
        dir: docs[0].dir.clone(),
        layers: layers.collect(),
    }
}
