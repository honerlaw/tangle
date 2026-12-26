//! Weighs the configs against each other and against `tangle.toml`, and gives every setting its
//! outcome.

use super::ctx::Repo;
use super::decide::Merge;
use super::found::{Exempt, Found, Outcome, Row, What};
use super::named;
use super::sources::find;
use crate::detect;
use anyhow::Result;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tangle_core::Config;

/// One value to write: `[external.<tool>]`, at the keys `at`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub tool: &'static str,
    pub at: Vec<String>,
    pub value: Value,
}

/// A config the import read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub source: PathBuf,
    /// Its table inside a manifest, or empty when the file is the config.
    pub table: String,
    /// Whether `tangle sync` writes a config in its place.
    pub synced: bool,
    /// Whether tangle runs its tool here; if not, nothing takes this config's place.
    pub runs: bool,
    /// Whether it extends a config that was not read.
    pub partial: bool,
}

/// What an import would write, and the report.
#[derive(Debug, Default)]
pub struct Plan {
    pub facts: Vec<Fact>,
    pub exemptions: Vec<Exempt>,
    pub rows: Vec<Row>,
    pub read: Vec<Read>,
    /// Configs their tools still read in place.
    pub stays: Vec<PathBuf>,
}

/// Read every config among `files` and decide what `config` (the `tangle.toml` there is) takes.
/// `cited` says whether the run has a reason to cite, so rule-offs become exemptions.
///
/// # Errors
///
/// When `config` itself is invalid.
pub fn plan(config: &Config, root: &Path, files: &[PathBuf], cited: bool) -> Result<Plan> {
    let resolved = detect::resolve(config, root, files)?;
    let deps = crate::biome::dependencies(root, files);
    let repo = Repo {
        root,
        files: files.iter().map(PathBuf::as_path).collect(),
        tsc: resolved.config.external.contains_key("tsc"),
        domains: crate::biome::enabled_domains(&deps),
    };
    let sources = find(&repo);
    let mut merge = Merge {
        config,
        resolved: &resolved,
        files,
        nested: &sources.chains,
        blocked: &sources.blocked,
        cited,
        facts: BTreeMap::new(),
        exemptions: BTreeSet::new(),
    };
    let transaction = merge.knows_transaction();
    let mut out = Plan::default();
    let mut lent = Vec::new();
    for chain in &sources.chains {
        for layer in &chain.layers {
            // A manifest's rows name the table they are in.
            let inside = layer.table.split('.').filter(|t| !t.is_empty());
            let shared = !layer.lent || layer.source == Path::new(".editorconfig");
            let facts = |f: &&Found| shared || matches!(f.what, What::Fact { .. });
            for f in layer.found.iter().filter(facts) {
                let row = Row {
                    source: layer.source.clone(),
                    key: inside.clone().map(str::to_string).chain(f.key.clone()).collect(),
                    item: f.item.clone(),
                    outcome: merge.outcome(chain, &layer.source, f, transaction),
                };
                let to = if layer.lent { &mut lent } else { &mut out.rows };
                to.push(row);
            }
        }
        let read = chain.layers.iter().filter(|l| !l.lent && is_config(l) && !is_absent(l));
        out.read.extend(read.map(|l| Read {
            source: l.source.clone(),
            table: l.table.clone(),
            synced: chain.kind.synced,
            runs: merge.runs(chain.kind.runs),
            partial: l.found.iter().any(misses_base),
        }));
    }
    count_lent(&mut out.rows, lent);
    let unread = sources.unread.into_iter().chain(files.iter().filter_map(|f| {
        let why = named::unread(root, f)?.to_string();
        Some((f.clone(), sources.shadowed.get(f).cloned().unwrap_or(why)))
    }));
    out.rows.extend(unread.map(|(source, why)| Row {
        source,
        key: Vec::new(),
        item: None,
        outcome: Outcome::NotCarried(why),
    }));
    out.facts = merge
        .facts
        .into_iter()
        .map(|((tool, at), (value, _))| Fact { tool, at, value })
        .collect();
    out.exemptions = merge.exemptions.into_iter().collect();
    out.stays = named::stays(files);
    Ok(out)
}

/// Whether a layer is one of the tool's configs, not what it reads or does without one.
fn is_config(layer: &super::chain::Layer) -> bool {
    layer.source != Path::new(".editorconfig") && !layer.found.iter().any(|f| f.key.is_empty() && f.item.is_some())
}

/// Whether a layer is a manifest's table that is not there.
fn is_absent(layer: &super::chain::Layer) -> bool {
    !layer.table.is_empty() && layer.found.is_empty()
}

/// A setting its own config does not use is still imported when a config that extends it does:
/// its row says so. One only the other reads has the other's row.
fn count_lent(rows: &mut Vec<Row>, lent: Vec<Row>) {
    for l in lent {
        let its = |r: &&mut Row| (&r.source, &r.key, &r.item) == (&l.source, &l.key, &l.item);
        match rows.iter_mut().find(its) {
            Some(row) => {
                if says_more(&l.outcome, &row.outcome) {
                    row.outcome = l.outcome;
                }
            }
            None => rows.push(l),
        }
    }
}

/// Whether one reader's outcome tells more than another's of the same setting.
fn says_more(one: &Outcome, other: &Outcome) -> bool {
    let rank = |o: &Outcome| match o {
        Outcome::Imported(_) => 3,
        Outcome::NotCarried(_) => 2,
        Outcome::Kept(_) => 1,
        _ => 0,
    };
    // A base's row stands until its value is imported; `.editorconfig` has two readers.
    rank(one) > rank(other) && (rank(one) == 3 || rank(other) == 0)
}

/// Whether a row is of a base or shared config that was not read.
fn misses_base(found: &Found) -> bool {
    let names_one = match found.key.as_slice() {
        [] => found.item.is_none(),
        [key] => key == "extend" || key == "extends",
        _ => false,
    };
    names_one && matches!(found.what, What::NotCarried(_))
}
