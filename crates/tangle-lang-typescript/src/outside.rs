//! Modules and packages that files outside the import graph use: a tool config's string literals,
//! a Worker's `main`, a Dockerfile's command, and the imports of files tangle does not parse
//! (`.html`, `.vue`, `.svelte`, `.astro`, `.mdx`).

use crate::session::{EXTENSIONS, TsSession, is_bare, package_name};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use tangle_core::commands::mentions;
use tangle_core::conventions::{Conventions, is_record};
use tangle_core::project::normalize;
use tangle_core::{LocalId, Outside, Project, Resolution};

/// Files that import modules but are not modules themselves.
const IMPORTERS: [&str; 5] = ["html", "vue", "svelte", "astro", "mdx"];

static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([^"\n]{1,300})"|'([^'\n]{1,300})'|`([^`\n$]{1,300})`"#).expect("regex"));
static IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\b(?:from|import)\s*\(?\s*["']([^"'\n]+)["']"#).expect("regex"));
static SCRIPT_SRC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)<script\b[^>]*?\ssrc\s*=\s*["']([^"']+)["']"#).expect("regex"));
/// `"main": "src/index.ts"` or `main = "src/index.ts"` in a wrangler config.
static MAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^[\s{]*"?main"?\s*[:=]\s*["']([^"'\n]+)["']"#).expect("regex"));

fn names_module(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
}

/// What everything outside the import graph uses.
pub fn used(session: &TsSession, project: &Project, conventions: &Conventions) -> Outside {
    let mut out = Outside::default();
    for f in project.files().iter().filter(|f| !is_record(f)) {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        let importer = IMPORTERS.contains(&ext);
        let config = conventions.is_tool_config(f);
        let worker = matches!(name, "wrangler.toml" | "wrangler.json" | "wrangler.jsonc");
        if !(importer || config || worker) || f.components().any(|c| c.as_os_str() == "node_modules") {
            continue;
        }
        let Ok(text) = project.read(f) else { continue };
        if importer {
            imports(session, f, &text, &mut out);
        } else if config {
            literals(session, conventions, f, &text, &mut out);
        } else {
            let dir = f.parent().unwrap_or(Path::new(""));
            let main = MAIN.captures_iter(&text).filter_map(|c| c.get(1));
            out.entries.extend(main.filter_map(|m| session.at(dir, m.as_str())));
        }
    }
    for (file, words) in mentions(project) {
        for w in words.iter().filter(|w| names_module(w)) {
            // `/app/dist/server.js` is the image's path: the directory it copied to is not ours.
            let w = w.trim_start_matches('/');
            let below = w.split_once('/').map(|(_, rest)| rest);
            let found = [Some(w), below]
                .into_iter()
                .flatten()
                .find_map(|w| session.named(conventions, &file, w));
            out.entries.extend(found);
        }
    }
    out
}

/// The specifiers of a file tangle does not parse, resolved as an import from there would be.
fn imports(session: &TsSession, file: &Path, text: &str, out: &mut Outside) {
    let dir = file.parent().unwrap_or(Path::new(""));
    let specifiers: BTreeSet<&str> = [&IMPORT, &SCRIPT_SRC]
        .into_iter()
        .flat_map(|r| r.captures_iter(text))
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str().split('?').next().unwrap_or_default())
        .collect();
    for spec in specifiers.into_iter().filter(|s| !s.contains("://") && !s.is_empty()) {
        if let Some(rooted) = spec.strip_prefix('/') {
            // A dev server serves the page's directory, and `public/` beside the sources.
            let public = dir
                .file_name()
                .is_some_and(|n| n == "public")
                .then(|| dir.parent())
                .flatten();
            let found = [Some(dir), public]
                .into_iter()
                .flatten()
                .find_map(|d| session.at(d, rooted));
            out.entries.extend(found);
            continue;
        }
        match session.resolve_outside(file, spec) {
            Resolution::Internal { module, .. } => out.entries.push(module),
            Resolution::External(package) => out.packages.push((file.to_path_buf(), package)),
            Resolution::Unresolved(_) | Resolution::Ignore => {}
        }
    }
}

/// A tool config's string literals: a path to a module makes it an entry, and any other may name a
/// package (a preset, an alias).
fn literals(session: &TsSession, conventions: &Conventions, file: &Path, text: &str, out: &mut Outside) {
    let found: BTreeSet<&str> = LITERAL
        .captures_iter(text)
        .filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)))
        // A command (`node server/start.cjs`) names files like any other words.
        .flat_map(|m| m.as_str().split_whitespace())
        .filter(|s| !s.contains(['*', '{']) && !s.contains("://"))
        .collect();
    let dir = file.parent().unwrap_or(Path::new(""));
    for s in found {
        let path = s.trim_start_matches("<rootDir>/");
        let module = if names_module(path) {
            session.named(conventions, file, path)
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

impl TsSession {
    /// The module at `path` from directory `dir` (both project-relative), build output mapped to
    /// its source and a missing extension filled in.
    fn at(&self, dir: &Path, path: &str) -> Option<LocalId> {
        let rel = normalize(&dir.join(path));
        if let Resolution::Internal { module, .. } = self.classify(&rel, "./entry", None) {
            return Some(module);
        }
        let name = rel.file_name()?.to_str()?;
        let parent = rel.parent().unwrap_or(Path::new(""));
        let r = self.plain.resolve(self.root.join(parent), &format!("./{name}")).ok()?;
        match self.classify(r.path(), "./entry", None) {
            Resolution::Internal { module, .. } => Some(module),
            _ => None,
        }
    }

    /// The module a file's text names by path: from the file's directory, else the root, else the
    /// one package that has it.
    fn named(&self, conventions: &Conventions, file: &Path, path: &str) -> Option<LocalId> {
        let dir = file.parent().unwrap_or(Path::new(""));
        self.at(dir, path).or_else(|| self.at(Path::new(""), path)).or_else(|| {
            let found: BTreeSet<LocalId> = conventions.packages().filter_map(|p| self.at(p, path)).collect();
            (found.len() == 1).then(|| found.first().copied()).flatten()
        })
    }

    /// Resolve `spec` as an import written in `file`, which is not a module.
    fn resolve_outside(&self, file: &Path, spec: &str) -> Resolution {
        if let Ok(r) = self.resolve_file(&self.root.join(file), spec) {
            return self.classify(r.path(), spec, None);
        }
        // A module beside or below the same package has the same tsconfig `paths`.
        let owner = file.ancestors().skip(1).find(|d| self.manifests.contains_key(*d));
        let neighbour = self
            .modules
            .iter()
            .position(|m| m.path.parent() == file.parent())
            .or_else(|| {
                self.modules
                    .iter()
                    .position(|m| owner.is_some_and(|o| m.path.starts_with(o)))
            });
        if let Some(r) = neighbour.and_then(|n| self.resolve_from(n, spec).ok()) {
            return self.classify(r.path(), spec, None);
        }
        if let Some(module) = self.framework_alias(file, spec) {
            return Resolution::Internal { module, symbol: None };
        }
        if is_bare(spec) {
            return self.workspace_resolve(spec, None);
        }
        Resolution::Ignore
    }

    /// The aliases `SvelteKit` and Nuxt define in a tsconfig they generate, which a checkout lacks:
    /// `$lib/x`, `~/x` and `@/x`.
    pub fn framework_alias(&self, file: &Path, spec: &str) -> Option<LocalId> {
        let (alias, rest) = spec.split_once('/').unwrap_or((spec, "index"));
        let (dependency, bases): (&str, &[&str]) = match alias {
            "$lib" => ("@sveltejs/kit", &["src/lib"]),
            "~" | "@" => ("nuxt", &["app", "", "src"]),
            "~~" | "@@" => ("nuxt", &[""]),
            _ => return None,
        };
        let package: PathBuf = file
            .ancestors()
            .skip(1)
            .find(|d| self.manifests.get(*d).is_some_and(|m| declares(m, dependency)))?
            .to_path_buf();
        bases.iter().find_map(|b| self.at(&package.join(b), rest))
    }
}

fn declares(manifest: &serde_json::Value, dependency: &str) -> bool {
    ["dependencies", "devDependencies"]
        .iter()
        .any(|s| manifest.get(s).and_then(|d| d.get(dependency)).is_some())
}
