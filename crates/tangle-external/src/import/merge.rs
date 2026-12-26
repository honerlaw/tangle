//! Weighs the configs against each other and against `tangle.toml`, and gives every setting its
//! outcome.

use super::ctx::Repo;
use super::decide::Merge;
use super::found::{Exempt, Outcome, Row};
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
        cited,
        facts: BTreeMap::new(),
        exemptions: BTreeSet::new(),
    };
    let transaction = merge.knows_transaction();
    let mut out = Plan::default();
    for chain in &sources.chains {
        for (n, layer) in chain.layers.iter().enumerate() {
            // A manifest's rows name the table they are in.
            let inside = chain.table.split('.').filter(|t| n == 0 && !t.is_empty());
            for f in &layer.found {
                out.rows.push(Row {
                    source: layer.source.clone(),
                    key: inside.clone().map(str::to_string).chain(f.key.clone()).collect(),
                    item: f.item.clone(),
                    outcome: merge.outcome(chain, &layer.source, f, transaction),
                });
            }
        }
        out.read.extend(
            chain
                .layers
                .iter()
                .enumerate()
                .filter(|(_, l)| is_config(l))
                .map(|(n, l)| Read {
                    source: l.source.clone(),
                    table: if n == 0 { chain.table.clone() } else { String::new() },
                    synced: chain.kind.synced,
                }),
        );
    }
    let unread = sources.unread.into_iter().chain(
        files
            .iter()
            .filter_map(|f| Some((f.clone(), named::unread(root, f)?.to_string()))),
    );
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
