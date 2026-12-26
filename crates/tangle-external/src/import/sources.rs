//! Finds each tool's configs the way the tool does: one live config per directory, with the
//! bases it extends.

use super::chain::{Layer, settle};
use super::ctx::Ctx;
use super::kinds::{KINDS, Kind, is_live_name};
use super::{Found, beneath, biome, load, not_carried, walk};
use crate::owned::GENERATED;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// One live config.
pub struct Chain {
    pub kind: &'static Kind,
    /// Its directory, root-relative.
    pub dir: String,
    /// The table it is inside a manifest (`tool.ruff`), or empty.
    pub table: String,
    /// The config, then the bases it extends, then what the tool reads beneath them.
    pub layers: Vec<Layer>,
}

/// Everything found, before configs are weighed against each other.
#[derive(Default)]
pub struct Sources {
    /// From the root down.
    pub chains: Vec<Chain>,
    /// Files that were not read, and why.
    pub unread: Vec<(PathBuf, String)>,
}

/// Facts about the repository the readers need.
pub struct Repo<'a> {
    pub root: &'a Path,
    pub files: BTreeSet<&'a Path>,
    pub tsc: bool,
    pub domains: BTreeSet<&'static str>,
}

/// A config as loaded: its file, its directory and what it says.
struct Doc {
    source: PathBuf,
    dir: String,
    value: Value,
}

pub fn find(repo: &Repo<'_>) -> Sources {
    let mut out = Sources::default();
    // A base two configs extend is read once.
    let mut read = BTreeSet::new();
    for kind in KINDS {
        for (dir, places) in live(repo, kind, &mut out.unread) {
            let (doc, table) = places;
            let docs = with_bases(repo, kind, doc, &mut read, &mut out.unread);
            out.chains.push(chain(repo, kind, dir, table, &docs));
        }
    }
    beneath::add(repo, &mut out);
    let depth = |dir: &str| if dir.is_empty() { 0 } else { dir.split('/').count() };
    out.chains.sort_by_key(|c| (depth(&c.dir), c.dir.clone()));
    for chain in &mut out.chains {
        chain.layers = settle(std::mem::take(&mut chain.layers));
    }
    out
}

/// The config each directory's tool reads. The others it has there are shadowed.
fn live(repo: &Repo<'_>, kind: &Kind, unread: &mut Vec<(PathBuf, String)>) -> BTreeMap<String, (Doc, String)> {
    let mut out: BTreeMap<String, (Doc, String)> = BTreeMap::new();
    for (name, table) in kind.places {
        for rel in repo.files.iter().filter(|f| f.file_name().is_some_and(|n| n == *name)) {
            let Some(dir) = speaks_for(repo, kind, rel) else {
                continue;
            };
            let refused = match (load::section(repo.root, rel, table), out.get(&dir)) {
                (Ok(None), _) => continue,
                (Err(e), _) => format!("{:#}", e.root_cause()),
                (Ok(Some(_)), Some((held, _))) => format!("{} reads {} instead", kind.name, held.source.display()),
                (Ok(Some(value)), None) => {
                    let doc = Doc {
                        source: rel.to_path_buf(),
                        dir: dir.clone(),
                        value,
                    };
                    out.insert(dir, (doc, table.join(".")));
                    continue;
                }
            };
            unread.push((rel.to_path_buf(), refused));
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

/// A config, then each base it extends that is not read on its own, nearest first.
fn with_bases(
    repo: &Repo<'_>,
    kind: &Kind,
    doc: Doc,
    read: &mut BTreeSet<PathBuf>,
    unread: &mut Vec<(PathBuf, String)>,
) -> Vec<Doc> {
    let mut out: Vec<Doc> = Vec::new();
    let mut waiting = vec![doc];
    while let Some(doc) = waiting.pop() {
        let ctx = context(repo, &doc.dir, true);
        let names = match kind.name {
            "ruff" => walk::strings(&doc.value["extend"]),
            "biome" => biome::bases(&doc.value),
            _ => Vec::new(),
        };
        // The stack gives the first of them back first, before its siblings.
        for base in names.iter().rev().filter_map(|n| ctx.base_file(n)) {
            if is_live_name(&base) || !read.insert(base.clone()) {
                continue;
            }
            match load::file(repo.root, &base) {
                Ok(value) => waiting.push(Doc {
                    dir: crate::tools::slash(base.parent().unwrap_or(Path::new(""))),
                    source: base,
                    value,
                }),
                Err(e) => unread.push((base, format!("{:#}", e.root_cause()))),
            }
        }
        out.push(doc);
    }
    out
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

fn chain(repo: &Repo<'_>, kind: &'static Kind, dir: String, table: String, docs: &[Doc]) -> Chain {
    let values: Vec<Value> = docs.iter().map(|d| d.value.clone()).collect();
    let formats = kind.name != "biome" || biome::formats(&values);
    let layers = docs
        .iter()
        .map(|d| Layer {
            source: d.source.clone(),
            found: if d.value.is_object() {
                (kind.read)(&context(repo, &d.dir, formats), &d.value)
            } else {
                vec![Found::new(
                    &[],
                    not_carried("it names a shared config, which tangle does not read"),
                )]
            },
        })
        .collect();
    Chain {
        kind,
        dir,
        table,
        layers,
    }
}
