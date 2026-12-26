//! Which scripts say what the style of a repository is: those its formatter formats, by the root
//! `.editorconfig`.

use super::ctx::Repo;
use super::keys::{self, Reader};
use super::{load, named};
use crate::biome::EXTENSIONS;
use globset::GlobBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::collections::BTreeSet;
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

/// A script, and what nested `.editorconfig`s make of the root one for it. Prettier merges them
/// setting by setting; Biome reads only the root one.
#[derive(Debug, Clone)]
pub struct Script<'a> {
    pub path: &'a Path,
    /// The formatter options a nested one sets.
    pub nested: BTreeSet<&'static str>,
    /// Whether one of them says `root = true`, so that nothing of the root one is left.
    pub cut: bool,
}

impl Default for Script<'_> {
    fn default() -> Self {
        Self {
            path: Path::new("a.ts"),
            nested: BTreeSet::new(),
            cut: false,
        }
    }
}

impl Script<'_> {
    /// Whether what the root one says of an option is not this script's.
    pub fn hides(&self, option: &str) -> bool {
        self.cut || self.nested.contains(option)
    }
}

/// The scripts whose style a config and the root `.editorconfig` give; where another config or
/// a nested `root = true` gives that of all, those.
pub fn scripts<'a>(repo: &'a Repo<'_>, of: &Governed<'_>) -> Vec<Script<'a>> {
    let configs = repo
        .files
        .iter()
        .filter(|f| f.ends_with(".editorconfig") && of.reader != Reader::Biome);
    let nested: Vec<(&Path, String)> = configs
        .filter_map(|f| Some((f.parent()?, load::read(repo.root, f).ok()?)))
        .filter(|(dir, _)| !dir.as_os_str().is_empty())
        .collect();
    let script = |path: &'a Path| {
        let mut out = Script {
            path,
            ..Script::default()
        };
        for (dir, text) in &nested {
            if let Ok(below) = path.strip_prefix(dir) {
                out.nested.extend(keys::set_for(text, below, of.reader));
                out.cut |= keys::is_root(text, of.reader);
            }
        }
        out
    };
    let all: Vec<Script<'a>> = formatted(repo, of).into_iter().map(script).collect();
    let own = some_or_all(all, |s| !of.others.iter().any(|d| s.path.starts_with(d)));
    some_or_all(own, |s| !s.cut)
}

fn some_or_all<'a>(all: Vec<Script<'a>>, keep: impl Fn(&Script<'a>) -> bool) -> Vec<Script<'a>> {
    let some: Vec<Script<'a>> = all.iter().filter(|s| keep(s)).cloned().collect();
    if some.is_empty() { all } else { some }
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
/// name it decides, and one that excludes names all beneath a directory too.
fn included(includes: &[String], file: &Path) -> bool {
    let names = |pattern: &String| {
        // Biome takes `./src` for `src`, but `!./src` for nothing.
        let (path, beneath) = match pattern.strip_prefix('!') {
            Some(out) => (out.trim_start_matches('!'), usize::MAX),
            None => (pattern.strip_prefix("./").unwrap_or(pattern), 1),
        };
        let mut glob = GlobBuilder::new(path.trim_end_matches('/'));
        let glob = glob.literal_separator(true).build().map(|g| g.compile_matcher());
        glob.is_ok_and(|g| file.ancestors().take(beneath).any(|a| g.is_match(a)))
    };
    let last = includes.iter().rev().find(|p| names(p));
    last.is_some_and(|p| !p.starts_with('!'))
}
