//! Which scripts say what the style of a repository is: those its formatter formats, by the root
//! `.editorconfig`.

use super::ctx::Repo;
use super::editorconfig::Reader;
use super::{load, named};
use crate::biome::EXTENSIONS;
use globset::GlobBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::Path;

/// The scripts under `dir`, less a tool's own config, what the formatter passes over, and what
/// another `.editorconfig` is nearer to. `includes` are Biome's own lists, if it has any.
pub fn scripts<'a>(repo: &'a Repo<'_>, dir: &str, reader: Reader, includes: &[Vec<String>]) -> Vec<&'a Path> {
    let ignored = ignored(repo, reader);
    let formats = |f: &Path| {
        let own = f.to_string_lossy().contains(".config.") || named::is_unread_prettier(f);
        let script = f
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e));
        let passed = ignored.matched_path_or_any_parents(f, false).is_ignore();
        let below = f.strip_prefix(dir).ok();
        script && !own && !passed && below.is_some_and(|b| includes.iter().all(|i| included(i, b)))
    };
    let all: Vec<&Path> = repo.files.iter().copied().filter(|f| formats(f)).collect();
    let nearer = |f: &Path| {
        let above = f.ancestors().skip(1).filter(|d| !d.as_os_str().is_empty());
        above
            .map(|d| d.join(".editorconfig"))
            .any(|e| repo.files.contains(e.as_path()))
    };
    let by_root: Vec<&Path> = all.iter().copied().filter(|f| !nearer(f)).collect();
    if by_root.is_empty() { all } else { by_root }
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
