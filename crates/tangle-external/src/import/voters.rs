//! Which scripts say what the style of a repository is: those its formatter formats, by the root
//! `.editorconfig`.

use super::ctx::Repo;
use super::keys::{self, Reader};
use super::sections::Section;
use super::{load, named};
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

/// A script, and what the nested `.editorconfig`s say of it. Prettier merges them over the root
/// one key by key; Biome reads only that.
#[derive(Debug, Clone)]
pub struct Script<'a> {
    pub path: &'a Path,
    /// Keys and values, the nearest last.
    pub nested: Vec<(String, String)>,
    /// Whether one of them says `root = true`, so that nothing of the root one is left.
    pub cut: bool,
}

impl Default for Script<'_> {
    fn default() -> Self {
        Self {
            path: Path::new("a.ts"),
            nested: Vec::new(),
            cut: false,
        }
    }
}

/// An `.editorconfig` beneath the root.
struct Nested<'a> {
    dir: &'a Path,
    sections: Vec<Section>,
    root: bool,
}

/// The scripts whose style a config and the root `.editorconfig` give; where other configs give
/// that of all, those.
pub fn scripts<'a>(repo: &'a Repo<'_>, of: &Governed<'_>) -> Vec<Script<'a>> {
    let nested = nested(repo, of.reader);
    let script = |path: &'a Path| {
        let mut out = Script {
            path,
            ..Script::default()
        };
        for n in &nested {
            let Ok(below) = path.strip_prefix(n.dir) else { continue };
            if n.root {
                out.nested.clear();
                out.cut = true;
            }
            let pairs = n.sections.iter().filter(|s| s.names(below)).flat_map(|s| &s.pairs);
            out.nested
                .extend(pairs.filter(|(k, _)| keys::option(k, of.reader).is_some()).cloned());
        }
        out
    };
    let all: Vec<Script<'a>> = formatted(repo, of).into_iter().map(script).collect();
    some_or_all(all, |s| !of.others.iter().any(|d| s.path.starts_with(d)))
}

/// Those a formatter can parse, the nearest to the root first.
fn nested<'a>(repo: &'a Repo<'_>, reader: Reader) -> Vec<Nested<'a>> {
    let there = |f: &&&Path| f.ends_with(".editorconfig") && f.components().count() > 1 && reader != Reader::Biome;
    let read = |f: &&'a Path| {
        let text = load::read(repo.root, f).ok()?;
        Some(Nested {
            dir: f.parent()?,
            sections: keys::parse(&text, reader)?,
            root: keys::is_root(&text, reader),
        })
    };
    let mut out: Vec<Nested<'a>> = repo.files.iter().filter(there).filter_map(read).collect();
    out.sort_by_key(|n| n.dir.components().count());
    out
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
