//! The base configs a Ruff or Biome config extends, read as the tool reads them.

use super::ctx::{Ctx, Repo};
use super::kinds::{Kind, Sources};
use super::{biome, load, walk};
use anyhow::Result;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A config as loaded: its file, its directory and what it says.
#[derive(Clone)]
pub struct Doc {
    pub source: PathBuf,
    pub dir: String,
    /// The table it is inside a manifest, or empty.
    pub table: String,
    pub value: Value,
}

/// Each directory's config.
pub type Live = BTreeMap<String, Doc>;

/// A config, then every base it extends, nearest first.
pub fn with_bases(repo: &Repo<'_>, kind: &Kind, doc: &Doc, live: &Live, found: &mut Sources) -> Vec<Doc> {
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
        waiting.extend(
            names
                .iter()
                .rev()
                .filter_map(|n| named(repo, kind, &doc, n, live, found)),
        );
        out.push(doc);
    }
    out
}

/// The base `doc` calls `name`, when it is a file here that can be read.
fn named(repo: &Repo<'_>, kind: &Kind, doc: &Doc, name: &str, live: &Live, found: &mut Sources) -> Option<Doc> {
    if name == "//" {
        return live.get("").cloned();
    }
    let source = context(repo, &doc.dir, true, &BTreeSet::new()).base_file(name)?;
    let read = base(repo, kind, source.clone());
    read.map_err(|e| {
        if found.failed.insert(source.clone()) {
            found.unread.push((source, format!("{:#}", e.root_cause())));
        }
    })
    .ok()
}

/// A base config. Ruff reads any as TOML, and of a manifest only `[tool.ruff]`, if it has one.
fn base(repo: &Repo<'_>, kind: &Kind, source: PathBuf) -> Result<Doc> {
    let (table, value) = if source.ends_with("pyproject.toml") {
        let inside = load::section(repo.root, &source, &["tool", "ruff"])?;
        (
            "tool.ruff",
            inside.unwrap_or_else(|| Value::Object(serde_json::Map::new())),
        )
    } else if kind.name == "ruff" {
        ("", load::toml(&load::read(repo.root, &source)?)?)
    } else {
        ("", load::file(repo.root, &source)?)
    };
    Ok(Doc {
        dir: crate::tools::slash(source.parent().unwrap_or(Path::new(""))),
        table: table.to_string(),
        value,
        source,
    })
}

pub fn context<'a>(repo: &'a Repo<'a>, dir: &'a str, formats: bool, failed: &'a BTreeSet<PathBuf>) -> Ctx<'a> {
    Ctx {
        root: repo.root,
        files: &repo.files,
        dir,
        formats,
        failed,
        tsc: repo.tsc,
        domains: &repo.domains,
    }
}
