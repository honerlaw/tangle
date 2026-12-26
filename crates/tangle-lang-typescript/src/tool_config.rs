//! What a tool config names in its text: entry modules, and packages (a preset, a plugin).

use crate::lookup::{Near, names_module};
use crate::session::{TsSession, is_bare, package_name};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use tangle_core::conventions::Conventions;
use tangle_core::project::normalize;
use tangle_core::{LocalId, Outside};

static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([^"\n]{1,300})"|'([^'\n]{1,300})'|`([^`\n$]{1,300})`"#).expect("regex"));
/// The value of a key that names a tool's entries: a string, a list or an object of them.
static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(?:entry|entries|entryPoints|input|schema)\s*:\s*(\[[^\]]*\]|\{[^}]*\}|["'`][^"'`\n]*["'`])"#)
        .expect("regex")
});
static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Za-z][\w-]*)\s*:").expect("regex"));

/// A tool config's string literals: a path to a module makes it an entry, and any other may name a
/// package (a preset, an alias).
pub fn literals(
    session: &TsSession,
    near: &Near,
    conventions: &Conventions,
    file: &Path,
    text: &str,
    out: &mut Outside,
) {
    let found: BTreeSet<&str> = LITERAL
        .captures_iter(text)
        .filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)))
        // A command (`node server/start.cjs`) names files like any other words.
        .flat_map(|m| m.as_str().split_whitespace())
        .filter(|s| !s.contains(['*', '{']) && !s.contains("://"))
        .collect();
    out.entries.extend(configured_entries(session, file, text));
    // `plugins: { tailwindcss: {} }` names a package as a key.
    let keys = KEY.captures_iter(text).filter_map(|c| c.get(1));
    out.packages
        .extend(keys.map(|k| (file.to_path_buf(), k.as_str().to_string())));
    let dir = file.parent().unwrap_or(Path::new(""));
    for s in found {
        let path = s.trim_start_matches("<rootDir>/");
        let module = if names_module(path) {
            session.named(near, conventions, file, path)
        } else if path.starts_with("./") || path.starts_with("../") {
            session.at(dir, path)
        } else {
            None
        };
        match module {
            Some(id) => out.entries.push(id),
            None if is_bare(s) => out.packages.push((file.to_path_buf(), package_name(s).to_string())),
            None => {}
        }
    }
}

/// What a tool config names as its entries (`entry: ['src/*.ts']`, `schema: './src/db'`), where a
/// glob or a path without an extension counts too.
fn configured_entries(session: &TsSession, file: &Path, text: &str) -> Vec<LocalId> {
    let dir = file.parent().unwrap_or(Path::new(""));
    let values = ENTRY.captures_iter(text).filter_map(|c| c.get(1));
    let paths: Vec<&str> = values
        .flat_map(|v| LITERAL.captures_iter(v.as_str()))
        .filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)))
        .map(|m| m.as_str())
        .collect();
    let (globs, plain): (Vec<&str>, Vec<&str>) = paths
        .into_iter()
        .filter(|p| !p.starts_with('!'))
        .partition(|p| p.contains('*'));
    let globs: Vec<String> = globs
        .iter()
        .map(|g| normalize(&dir.join(g)).to_string_lossy().replace('\\', "/"))
        .collect();
    let mut out: Vec<LocalId> = plain.iter().filter_map(|p| session.at(dir, p)).collect();
    if let Ok(set) = tangle_core::project::build_globset(&globs) {
        let matched = session
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| set.is_match(&m.path));
        out.extend(matched.map(|(i, _)| i));
    }
    out
}
