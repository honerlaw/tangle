//! Where a framework or a tool dictates a JavaScript or TypeScript module's exports, as Biome
//! globs: the files [`crate::biome::FRAMEWORK_REQUIREMENT`] is off in.
//!
//! The first override holds the tool configs: `.<tool>rc.*` anywhere and `*.config.*` beside
//! each manifest. Then each npm package with framework files gets one override: the globs of
//! its frameworks (its own and those of packages above it), from its directory, followed by
//! `!<package>/**` for every npm package below it. A file is then in exactly when its nearest
//! `package.json`'s frameworks load it, as [`Conventions::dictates`] judges. The files React
//! Router's `app/routes.ts` names are paths, not shapes, and are left out, so the synced
//! `biome.jsonc` does not change with every route.

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};
use tangle_core::conventions::Conventions;

/// The extensions Biome lints for tangle.
pub const EXTENSIONS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];

/// Characters Biome's globs read as syntax; a path is written with each escaped.
const GLOB_SYNTAX: &[char] = &['\\', '*', '?', '[', ']', '{', '}', '!'];

/// The overrides' `includes`, relative to the project root.
pub struct Dictated {
    pub overrides: Vec<Vec<String>>,
}

impl Dictated {
    #[must_use]
    pub fn load(root: &Path, files: &[PathBuf]) -> Self {
        let conventions = Conventions::from_files(files, |f| std::fs::read_to_string(root.join(f)).ok());
        let ext = extensions();
        let mut tools = vec![format!("**/.*rc{ext}")];
        tools.extend(
            conventions
                .packages()
                .map(|dir| format!("{}*.config{ext}", prefix(dir))),
        );
        let packages: Vec<(&Path, Vec<String>)> = conventions.framework_patterns().collect();
        let mut overrides = vec![tools];
        for (dir, patterns) in &packages {
            let mut globs: Vec<String> = patterns.iter().flat_map(|p| biome_globs(dir, p)).collect();
            if globs.is_empty() {
                continue;
            }
            let below = packages
                .iter()
                .map(|(d, _)| *d)
                .filter(|d| d != dir && d.starts_with(dir));
            globs.extend(below.map(|d| format!("!{}/**", literal(d))));
            dedup(&mut globs);
            overrides.push(globs);
        }
        Dictated { overrides }
    }

    /// The overrides anchored at `root`, for a config tangle writes outside the project: Biome
    /// reads an override's globs from the config file's directory, so the run config needs
    /// absolute ones. The synced `biome.jsonc` sits at the root and keeps them relative.
    #[must_use]
    pub fn anchored(&self, root: &Path) -> Vec<Vec<String>> {
        let base = literal(root);
        let base = base.trim_end_matches('/');
        let at = |g: &String| match g.strip_prefix('!') {
            Some(rest) => format!("!{base}/{rest}"),
            None => format!("{base}/{g}"),
        };
        self.overrides.iter().map(|o| o.iter().map(at).collect()).collect()
    }

    /// Whether Biome would apply one of the overrides to `path` (project-relative): some
    /// override's globs match it and none of that override's negations do. Globs are read as
    /// Biome reads them: `*` inside one directory, `{…}` alternatives and `\` escapes.
    pub fn matcher(&self) -> impl Fn(&Path) -> bool + use<> {
        let sets: Vec<(GlobSet, GlobSet)> = self
            .overrides
            .iter()
            .map(|o| {
                let (neg, pos): (Vec<&String>, Vec<&String>) = o.iter().partition(|g| g.starts_with('!'));
                (
                    set(pos.into_iter().map(String::as_str)),
                    set(neg.iter().map(|g| &g[1..])),
                )
            })
            .collect();
        move |path: &Path| sets.iter().any(|(pos, neg)| pos.is_match(path) && !neg.is_match(path))
    }
}

/// Whether Biome lints `path` at all: a JavaScript or TypeScript file.
#[must_use]
pub fn is_script(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
}

fn set<'a>(globs: impl Iterator<Item = &'a str>) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for g in globs {
        if let Ok(glob) = GlobBuilder::new(g)
            .literal_separator(true)
            .backslash_escape(true)
            .build()
        {
            b.add(glob);
        }
    }
    b.build().unwrap_or_default()
}

fn extensions() -> String {
    format!(".{{{}}}", EXTENSIONS.join(","))
}

fn dedup(globs: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    globs.retain(|g| seen.insert(g.clone()));
}

/// `dir/`, escaped, or nothing for the root.
fn prefix(dir: &Path) -> String {
    if dir.as_os_str().is_empty() {
        String::new()
    } else {
        format!("{}/", literal(dir))
    }
}

/// `path` as a Biome glob that matches only itself.
fn literal(path: &Path) -> String {
    let mut out = String::new();
    for c in path.to_string_lossy().chars() {
        if GLOB_SYNTAX.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A `globset` pattern from a package directory, without the extension, as Biome globs: each
/// `{…}` expanded (Biome cannot nest them), each `[…]` class spelled out as `{…}` (Biome has none),
/// `/**` at the end followed by `/*`, and the script extensions added. A pattern whose class is not
/// a plain range or list is left out, which no framework row has.
fn biome_globs(dir: &Path, pattern: &str) -> Vec<String> {
    let (prefix, ext) = (prefix(dir), extensions());
    crate::owned::expand_braces(pattern)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let p = classes(&p)?;
            let tail = if p == "**" || p.ends_with("/**") { "/*" } else { "" };
            Some(format!("{prefix}{p}{tail}{ext}"))
        })
        .collect()
}

/// `icon[0-9]` as `icon{0,1,…,9}`; at most one class per pattern, as in the framework table.
fn classes(p: &str) -> Option<String> {
    let Some(open) = p.find('[') else {
        return Some(p.to_string());
    };
    let close = open + p[open..].find(']')?;
    let body: Vec<char> = p[open + 1..close].chars().collect();
    let mut set = Vec::new();
    let mut i = 0;
    while i < body.len() {
        if i + 2 < body.len() && body[i + 1] == '-' {
            set.extend(body[i]..=body[i + 2]);
            i += 3;
        } else {
            set.push(body[i]);
            i += 1;
        }
    }
    if set.is_empty() || set.iter().any(|c| GLOB_SYNTAX.contains(c) || *c == ',') || p[close..].contains('[') {
        return None;
    }
    let alternatives: Vec<String> = set.iter().map(char::to_string).collect();
    Some(format!(
        "{}{{{}}}{}",
        &p[..open],
        alternatives.join(","),
        &p[close + 1..]
    ))
}

#[cfg(test)]
mod tests;
