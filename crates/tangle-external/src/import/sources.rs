//! Finds each tool's configs the way the tool does: one live config per directory, with the
//! bases it extends.

use super::chain::{Layer, settle};
use super::ctx::{Ctx, Repo};
use super::found::{Found, not_carried};
use super::kinds::{Chain, KINDS, Kind, Sources};
use super::{beneath, biome, load, walk};
use crate::owned::GENERATED;
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A config as loaded: its file, its directory and what it says.
#[derive(Clone)]
struct Doc {
    source: PathBuf,
    dir: String,
    /// The table it is inside a manifest, or empty.
    table: String,
    value: Value,
}

/// Each directory's config.
type Live = BTreeMap<String, Doc>;

pub fn find(repo: &Repo<'_>) -> Sources {
    let mut out = Sources::default();
    for kind in KINDS {
        let live = live(repo, kind, &mut out);
        let mut chains: Vec<Vec<Doc>> = live
            .values()
            .map(|doc| with_bases(repo, kind, doc, &live, &mut out.unread))
            .collect();
        chains.sort_by_key(|c| (depth(&c[0].dir), c[0].dir.clone()));
        let chains = on_their_own(repo, &live, &chains, &out.blocked);
        let mut reported: BTreeSet<PathBuf> = chains.iter().map(|c| c[0].source.clone()).collect();
        for docs in chains {
            out.chains.push(chain(repo, kind, &docs, &mut reported));
        }
    }
    beneath::add(repo, &mut out);
    out.chains.sort_by_key(|c| (depth(&c.dir), c.dir.clone()));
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
fn on_their_own(repo: &Repo<'_>, live: &Live, chains: &[Vec<Doc>], blocked: &[(&str, String)]) -> Vec<Vec<Doc>> {
    let governed: BTreeSet<&str> = repo
        .files
        .iter()
        .filter(|f| f.extension().and_then(|e| e.to_str()).is_some_and(lints))
        .filter_map(|f| {
            let mut above = f.ancestors().skip(1).map(crate::tools::slash);
            let dir = above.find(|d| live.contains_key(d) || blocked.iter().any(|(_, b)| b == d))?;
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

/// Whether Ruff or Biome, the tools whose configs extend others, lints files of this extension.
fn lints(extension: &str) -> bool {
    ["py", "pyi", "ipynb"].contains(&extension) || crate::biome::EXTENSIONS.contains(&extension)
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

/// A config, then every base it extends, nearest first.
fn with_bases(repo: &Repo<'_>, kind: &Kind, doc: &Doc, live: &Live, unread: &mut Vec<(PathBuf, String)>) -> Vec<Doc> {
    let mut out: Vec<Doc> = Vec::new();
    let mut waiting = vec![doc.clone()];
    while let Some(doc) = waiting.pop() {
        if out.iter().any(|d| d.source == doc.source) {
            continue;
        }
        let names = match kind.name {
            "ruff" => walk::strings(&doc.value["extend"]),
            "biome" => biome::bases(&doc.value),
            _ => Vec::new(),
        };
        // The stack gives the first of them back first, before its siblings.
        waiting.extend(names.iter().rev().filter_map(|n| named(repo, &doc, n, live, unread)));
        out.push(doc);
    }
    out
}

/// The base `doc` calls `name`, when it is a file here that can be read.
fn named(repo: &Repo<'_>, doc: &Doc, name: &str, live: &Live, unread: &mut Vec<(PathBuf, String)>) -> Option<Doc> {
    if name == "//" {
        return live.get("").cloned();
    }
    let source = context(repo, &doc.dir, true).base_file(name)?;
    base(repo, source.clone())
        .map_err(|e| {
            let row = (source, format!("{:#}", e.root_cause()));
            if !unread.contains(&row) {
                unread.push(row);
            }
        })
        .ok()
}

/// A base config; one in a manifest is its `[tool.ruff]`.
fn base(repo: &Repo<'_>, source: PathBuf) -> Result<Doc> {
    let inside: &[&str] = if source.ends_with("pyproject.toml") {
        &["tool", "ruff"]
    } else {
        &[]
    };
    let table = inside.join(".");
    let value = load::section(repo.root, &source, inside)?;
    Ok(Doc {
        dir: crate::tools::slash(source.parent().unwrap_or(Path::new(""))),
        value: value.with_context(|| format!("a config extends it, and it has no [{table}]"))?,
        source,
        table,
    })
}

fn context<'a>(repo: &'a Repo<'a>, dir: &'a str, formats: bool) -> Ctx<'a> {
    Ctx {
        root: repo.root,
        files: &repo.files,
        dir,
        formats,
        tsc: repo.tsc,
        domains: &repo.domains,
    }
}

fn chain(repo: &Repo<'_>, kind: &'static Kind, docs: &[Doc], reported: &mut BTreeSet<PathBuf>) -> Chain {
    let values: Vec<Value> = docs.iter().map(|d| d.value.clone()).collect();
    let formats = kind.name != "biome" || biome::formats(&values);
    let layers = docs.iter().enumerate().map(|(n, d)| Layer {
        source: d.source.clone(),
        table: d.table.clone(),
        lent: n > 0 && !reported.insert(d.source.clone()),
        found: if d.value.is_object() {
            (kind.read)(&context(repo, &d.dir, formats), &d.value)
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
