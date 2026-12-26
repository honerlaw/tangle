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

/// The scripts it speaks for that take their style from the root `.editorconfig`, whose text is
/// `root`; `None` when it has scripts and nested ones give the style of them all.
pub fn scripts<'a>(repo: &'a Repo<'_>, of: &Governed<'_>, root: &str) -> Option<Vec<&'a Path>> {
    let all = formatted(repo, of);
    let nested = nested(repo, of.reader, root, &all);
    let under = |f: &Path, dirs: &[&Path]| dirs.iter().any(|d| f.starts_with(d));
    let styled: Vec<&Path> = all.iter().copied().filter(|f| !under(f, &nested)).collect();
    if styled.is_empty() && !all.is_empty() {
        return None;
    }
    let others: Vec<&Path> = of.others.iter().map(Path::new).collect();
    let own: Vec<&Path> = styled.iter().copied().filter(|f| !under(f, &others)).collect();
    Some(if own.is_empty() { styled } else { own })
}

/// The scripts under a config's directory, less a tool's own config and what the formatter
/// passes over.
pub fn formatted<'a>(repo: &'a Repo<'_>, of: &Governed<'_>) -> Vec<&'a Path> {
    let ignored = ignored(repo, of);
    let formats = |f: &Path| {
        let own = f.to_string_lossy().contains(".config.") || named::is_unread_prettier(f);
        let script = f
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e));
        let passed = ignored.iter().any(|(dir, names)| {
            f.strip_prefix(dir)
                .is_ok_and(|f| names.matched_path_or_any_parents(f, false).is_ignore())
        });
        let below = f.strip_prefix(of.dir).ok();
        script && !own && !passed && below.is_some_and(|b| of.includes.iter().all(|i| included(i, b)))
    };
    repo.files.iter().copied().filter(|f| formats(f)).collect()
}

/// The directories whose own `.editorconfig` gives their style. Biome reads only the root one.
fn nested<'a>(repo: &'a Repo<'_>, reader: Reader, root: &str, scripts: &[&Path]) -> Vec<&'a Path> {
    let configs = repo
        .files
        .iter()
        .filter(|f| f.ends_with(".editorconfig") && reader != Reader::Biome);
    let dirs = configs.filter_map(|f| Some((f.parent()?, load::read(repo.root, f).ok()?)));
    let own = dirs.filter(|(dir, text)| {
        let beneath: Vec<&Path> = scripts.iter().filter_map(|f| f.strip_prefix(dir).ok()).collect();
        !dir.as_os_str().is_empty() && editorconfig::replaces(text, root, &beneath)
    });
    own.map(|(dir, _)| dir).collect()
}

/// What the `.prettierignore` at the root and the one beside the config name, for Prettier.
fn ignored<'a>(repo: &Repo<'_>, of: &'a Governed<'_>) -> Vec<(&'a str, Gitignore)> {
    if of.reader == Reader::Biome {
        return Vec::new();
    }
    let dirs = if of.dir.is_empty() { vec![""] } else { vec!["", of.dir] };
    let read = |dir: &'a str| {
        let text = load::read(repo.root, &Path::new(dir).join(".prettierignore")).ok()?;
        let mut names = GitignoreBuilder::new("");
        for line in text.lines() {
            // A line it cannot parse ignores nothing.
            let _ = names.add_line(None, line);
        }
        Some((dir, names.build().ok()?))
    };
    dirs.into_iter().filter_map(read).collect()
}

/// Whether Biome's `includes` take a file, given from the config's directory: the last pattern to
/// match it, or a directory it is in, decides.
fn included(includes: &[String], file: &Path) -> bool {
    let names = |pattern: &str| {
        let mut glob = GlobBuilder::new(pattern.strip_prefix("./").unwrap_or(pattern).trim_end_matches('/'));
        let glob = glob.literal_separator(true).build().map(|g| g.compile_matcher());
        glob.is_ok_and(|g| file.ancestors().any(|a| g.is_match(a)))
    };
    // Biome takes `./src` for `src`, but `!./src` for nothing.
    let matches = |p: &&String| !p.starts_with("!./") && names(p.trim_start_matches('!'));
    let last = includes.iter().rev().find(matches);
    last.is_some_and(|p| !p.starts_with('!'))
}
