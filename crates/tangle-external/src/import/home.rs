//! Where a repository uses Prettier, and which directories have a config of their own.

use super::ctx::Repo;
use super::found::{What, not_carried};
use super::keys::Reader;
use super::kinds::{Chain, Sources};
use super::version::Version;
use super::voters::Governed;
use super::{named, version, voters};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Where Prettier is used.
pub struct Home {
    /// The directory whose style is the one to import.
    pub dir: String,
    /// The file that shows it.
    pub source: PathBuf,
    /// The newest version asked for.
    pub version: Version,
    /// The directory above it that depends on Prettier, or itself.
    pub top: String,
}

/// The directory nearest the root that depends on Prettier or configures it; where that has no
/// config and most scripts are under others, the one whose config most scripts have.
pub fn home(repo: &Repo<'_>, out: &Sources) -> Option<Home> {
    let depends = version::dependency(repo);
    let version = depends.as_ref().map_or(version::NEWEST, |(_, version)| *version);
    let unread = repo.files.iter().filter(|f| named::is_unread_prettier(f));
    let unread = unread.map(|f| (parent(f), f.to_path_buf()));
    let read = out.chains.iter().filter(|c| c.kind.name == "prettier");
    let configs = read.map(|c| (c.dir.clone(), c.layers[0].source.clone())).chain(unread);
    let configured = configured(repo, out, "prettier");
    let manifest = depends.map(|(m, _)| (parent(&m), m));
    let top = manifest.as_ref().map(|(dir, _)| dir.clone());
    let depth = |dir: &str| Path::new(dir).components().count();
    let (dir, source) = match manifest {
        Some((dir, _)) if configured_below(repo, &dir, &configured) => {
            let has = governed(repo, &dir, &configured);
            let has = |dir: &str| has.get(dir).copied().unwrap_or(0);
            configs.min_by_key(|(dir, _)| (std::cmp::Reverse(has(dir)), depth(dir)))
        }
        manifest => manifest.into_iter().chain(configs).min_by_key(|(dir, _)| depth(dir)),
    }?;
    let top = top
        .filter(|top| Path::new(&dir).starts_with(top))
        .unwrap_or_else(|| dir.clone());
    Some(Home {
        dir,
        source,
        version,
        top,
    })
}

/// How many of Prettier's files under `dir` each config is the nearest to; those that have none
/// are under no name.
fn governed(repo: &Repo<'_>, dir: &str, configured: &[String]) -> BTreeMap<String, usize> {
    let configured: BTreeSet<&str> = configured.iter().map(String::as_str).collect();
    let mut out = BTreeMap::new();
    for f in voters::formatted(repo, &everything(dir)) {
        let mut above = f.ancestors().skip(1).map(crate::tools::slash);
        if let Some(d) = above.find(|d| configured.contains(d.as_str())) {
            *out.entry(d).or_insert(0) += 1;
        }
    }
    out
}

/// Gives no style from a config beneath the root that is no script's (`docs/.prettierrc`), unless
/// there are no scripts to say so.
pub fn of_no_script(repo: &Repo<'_>, out: &mut Sources) {
    if voters::formatted(repo, &everything("")).is_empty() {
        return;
    }
    let governed = governed(repo, "", &configured(repo, out, "prettier"));
    let idle = |c: &&mut Chain| c.kind.name == "prettier" && !c.dir.is_empty() && !governed.contains_key(&c.dir);
    let found = out.chains.iter_mut().filter(idle).flat_map(|c| &mut c.layers);
    for f in found
        .flat_map(|l| &mut l.found)
        .filter(|f| matches!(f.what, What::Fact { .. }))
    {
        f.what = not_carried("no script takes its style from this config");
    }
}

/// Whether Prettier's scripts are all outside `dir`.
pub fn is_idle(repo: &Repo<'_>, dir: &str) -> bool {
    let scripts = |dir| voters::formatted(repo, &everything(dir)).len();
    scripts(dir) == 0 && scripts("") > 0
}

/// Prettier's files under `dir`.
fn everything(dir: &str) -> Governed<'_> {
    Governed {
        dir,
        reader: Reader::Prettier { major: 0 },
        includes: Vec::new(),
        others: Vec::new(),
    }
}

/// Whether `dir` has no config, and those of the directories beneath it have most of its scripts:
/// then Prettier's defaults are not the style there.
fn configured_below(repo: &Repo<'_>, dir: &str, configured: &[String]) -> bool {
    let scripts = voters::formatted(repo, &everything(dir));
    let below = |f: &&&Path| configured.iter().any(|d| f.starts_with(d));
    !configured.iter().any(|d| Path::new(dir).starts_with(d))
        && scripts.iter().filter(below).count() * 2 > scripts.len()
}

/// The directories with a config of the tool's, read or not.
pub fn configured(repo: &Repo<'_>, out: &Sources, tool: &str) -> Vec<String> {
    let read = out.chains.iter().filter(|c| c.kind.name == tool).map(|c| c.dir.clone());
    let blocked = out
        .blocked
        .iter()
        .filter(|(k, _)| *k == tool)
        .map(|(_, dir)| dir.clone());
    let programs = repo
        .files
        .iter()
        .filter(|f| tool == "prettier" && named::is_unread_prettier(f));
    read.chain(blocked).chain(programs.map(|f| parent(f))).collect()
}

pub fn beneath_it(dirs: &[String], dir: &str) -> Vec<String> {
    let beneath = |d: &&String| *d != dir && Path::new(d).starts_with(dir);
    dirs.iter().filter(beneath).cloned().collect()
}

fn parent(file: &Path) -> String {
    crate::tools::slash(file.parent().unwrap_or(Path::new("")))
}
