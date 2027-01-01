//! What a tool config names in its text: entry modules, and packages (a preset, a plugin).

use crate::lookup::{Near, names_module};
use crate::package::package_name;
use crate::session::{TsSession, is_bare};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use tangle_core::conventions::Conventions;
use tangle_core::project::{globs, normalize};
use tangle_core::{LocalId, Outside};

static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([^"\n]{1,300})"|'([^'\n]{1,300})'|`([^`\n$]{1,300})`"#).expect("regex"));
/// The value of a key that names a tool's entries: a string, a list or an object of them, or a call
/// (`resolve(__dirname, 'src/lib')`).
static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\b(entry|entries|entryPoints|input|schema)\s*:\s*(\[[^\]]*\]|\{[^}]*\}|["'`][^"'`\n]*["'`]|[\w.]+\([^)]*\))"#,
    )
    .expect("regex")
});
static PLUGINS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:plugins|presets)\s*:\s*\{").expect("regex"));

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
    let keys = plugin_keys(text).into_iter().filter(|k| is_bare(k));
    out.packages.extend(keys.map(|k| (file.to_path_buf(), k.to_string())));
    let dir = file.parent().unwrap_or(Path::new(""));
    let jest = file
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("jest."));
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
            None if is_bare(s) => {
                out.packages.push((file.to_path_buf(), package_name(s).to_string()));
                // Jest's short name: `testEnvironment: "jsdom"`.
                if jest {
                    out.packages.push((file.to_path_buf(), format!("jest-environment-{s}")));
                }
            }
            None => {}
        }
    }
}

/// What a tool config names as its entries (`entry: ['src/*.ts']`, `schema: './src/db'`), where a
/// glob or a path without an extension counts too. `input` is an entry only to a bundler: other
/// tools scan it (a translation extractor's `input: ['src/**/*.ts']` runs nothing).
fn configured_entries(session: &TsSession, file: &Path, text: &str) -> Vec<LocalId> {
    let dir = file.parent().unwrap_or(Path::new(""));
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let bundler = ["vite", "vitest", "rollup", "rolldown"]
        .iter()
        .any(|b| name.starts_with(&format!("{b}.")));
    let paths: Vec<&str> = ENTRY
        .captures_iter(text)
        .filter(|c| bundler || &c[1] != "input")
        .filter_map(|c| c.get(2))
        .flat_map(|v| LITERAL.captures_iter(v.as_str()))
        .filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)))
        .map(|m| m.as_str())
        .collect();
    let (patterns, plain): (Vec<&str>, Vec<&str>) = paths
        .into_iter()
        .filter(|p| !p.starts_with('!'))
        .partition(|p| p.contains(['*', '{']));
    let mut out: Vec<LocalId> = plain.iter().filter_map(|p| session.at(dir, p)).collect();
    if !patterns.is_empty() {
        let set = globs(
            patterns
                .iter()
                .map(|g| normalize(&dir.join(g)).to_string_lossy().replace('\\', "/")),
        );
        let matched = session.modules.iter().enumerate();
        out.extend(matched.filter(|(_, m)| set.is_match(&m.path)).map(|(i, _)| i));
    }
    out
}

/// The keys of each `plugins: { … }` or `presets: { … }`: packages, as `PostCSS` has them.
fn plugin_keys(text: &str) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for m in PLUGINS.find_iter(text) {
        let mut depth = 1usize;
        let mut key = m.end();
        // At any depth: `...(production ? { cssnano: {} } : {})`.
        for (i, c) in text[m.end()..].char_indices().map(|(i, c)| (m.end() + i, c)) {
            match c {
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' => depth -= 1,
                ':' => {
                    out.insert(text[key..i].trim().trim_matches(['"', '\'']));
                }
                _ => {}
            }
            if depth == 0 {
                break;
            }
            if matches!(c, ',' | '\n' | '{' | '(') {
                key = i + 1;
            }
        }
    }
    out
}
