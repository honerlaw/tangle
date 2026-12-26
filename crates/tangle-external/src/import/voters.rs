//! Which scripts say what the style of a repository is: those its formatter formats, by the root
//! `.editorconfig`.

use super::ctx::Repo;
use super::editorconfig::Reader;
use super::{editorconfig, load, named};
use crate::biome::EXTENSIONS;
use globset::GlobBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::Path;

/// The files one config speaks for.
pub struct Governed<'a> {
    pub dir: &'a str,
    pub reader: Reader,
    /// Biome's own lists, if it has any: each must take a file.
    pub includes: Vec<Vec<String>>,
    /// The directories beneath with a config of their own.
    pub others: Vec<String>,
}

/// The scripts it speaks for, less a tool's own config and what the formatter passes over; and
/// of those, the ones that take their style from the root `.editorconfig`, whose text is `root`.
pub fn scripts<'a>(repo: &'a Repo<'_>, of: &Governed<'_>, root: &str) -> Vec<&'a Path> {
    let ignored = ignored(repo, of.reader);
    let formats = |f: &Path| {
        let own = f.to_string_lossy().contains(".config.") || named::is_unread_prettier(f);
        let script = f
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e));
        let passed = ignored.matched_path_or_any_parents(f, false).is_ignore();
        let below = f.strip_prefix(of.dir).ok();
        script && !own && !passed && below.is_some_and(|b| of.includes.iter().all(|i| included(i, b)))
    };
    let all: Vec<&Path> = repo.files.iter().copied().filter(|f| formats(f)).collect();
    let others = nested(repo, of.reader, root);
    let elsewhere = |f: &Path| of.others.iter().any(|d| f.starts_with(d)) || others.iter().any(|d| f.starts_with(d));
    let here: Vec<&Path> = all.iter().copied().filter(|f| !elsewhere(f)).collect();
    if here.is_empty() { all } else { here }
}

/// The directories whose own `.editorconfig` gives their style. Biome reads only the root one.
fn nested<'a>(repo: &'a Repo<'_>, reader: Reader, root: &str) -> Vec<&'a Path> {
    let configs = repo
        .files
        .iter()
        .filter(|f| f.ends_with(".editorconfig") && reader != Reader::Biome);
    let dirs = configs.filter_map(|f| Some((f.parent()?, load::read(repo.root, f).ok()?)));
    let own = dirs.filter(|(dir, text)| !dir.as_os_str().is_empty() && editorconfig::replaces(text, root));
    own.map(|(dir, _)| dir).collect()
}

/// What `.prettierignore` names, for Prettier.
fn ignored(repo: &Repo<'_>, reader: Reader) -> Gitignore {
    let mut out = GitignoreBuilder::new("");
    if reader != Reader::Biome
        && let Ok(text) = load::read(repo.root, Path::new(".prettierignore"))
    {
        for line in text.lines() {
            // A line it cannot parse ignores nothing.
            let _ = out.add_line(None, line);
        }
    }
    out.build().unwrap_or_else(|_| Gitignore::empty())
}

/// Whether Biome's `includes` take a file, given from the config's directory: the last pattern to
/// match it, or a directory it is in, decides.
fn included(includes: &[String], file: &Path) -> bool {
    let names = |pattern: &str| {
        let mut glob = GlobBuilder::new(pattern.trim_end_matches('/'));
        let glob = glob.literal_separator(true).build().map(|g| g.compile_matcher());
        glob.is_ok_and(|g| file.ancestors().any(|a| g.is_match(a)))
    };
    let last = includes.iter().rev().find(|p| names(p.trim_start_matches('!')));
    last.is_some_and(|p| !p.starts_with('!'))
}
