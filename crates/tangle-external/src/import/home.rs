//! Where a repository uses Prettier, and which directories have a config of their own.

use super::ctx::Repo;
use super::editorconfig::Reader;
use super::kinds::Sources;
use super::version::Version;
use super::voters::Governed;
use super::{named, version, voters};
use std::path::{Path, PathBuf};

/// Where Prettier is used, the file that shows it, and the newest version asked for.
pub fn home(repo: &Repo<'_>, out: &Sources) -> Option<(String, PathBuf, Version)> {
    let depends = version::dependency(repo);
    let version = depends.as_ref().map_or(version::NEWEST, |(_, version)| *version);
    let unread = repo.files.iter().filter(|f| named::is_unread_prettier(f));
    let unread = unread.map(|f| (parent(f), f.to_path_buf()));
    let read = out.chains.iter().filter(|c| c.kind.name == "prettier");
    let configs = read.map(|c| (c.dir.clone(), c.layers[0].source.clone())).chain(unread);
    let manifest = depends.map(|(m, _)| (parent(&m), m));
    let manifest = manifest.filter(|(dir, _)| !configured_below(repo, dir, &configured(repo, out, "prettier")));
    let all = manifest.into_iter().chain(configs);
    let (dir, source) = all.min_by_key(|(dir, _)| Path::new(dir).components().count())?;
    Some((dir, source, version))
}

/// Whether `dir` has no config, and those of the directories beneath it have most of its scripts:
/// then Prettier's defaults are not the style there.
fn configured_below(repo: &Repo<'_>, dir: &str, configured: &[String]) -> bool {
    let of = Governed {
        dir,
        reader: Reader::Prettier { major: 0 },
        includes: Vec::new(),
        others: Vec::new(),
    };
    let scripts = voters::formatted(repo, &of);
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
