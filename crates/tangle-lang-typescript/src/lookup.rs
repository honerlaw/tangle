//! Finding the module that a file outside the import graph names.

use crate::session::{EXTENSIONS, TsSession, is_bare};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use tangle_core::conventions::Conventions;
use tangle_core::project::normalize;
use tangle_core::{LocalId, Resolution};

pub fn names_module(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
}

fn stem(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    name.split('.').next().unwrap_or_default().to_string()
}

/// A module beside a file that is none, or under the same package: it has the tsconfig whose
/// `paths` the file's imports use.
pub struct Near {
    beside: HashMap<PathBuf, LocalId>,
    below: HashMap<PathBuf, LocalId>,
    /// Module names up to the first dot: what no module is called, no package needs asking for.
    stems: HashSet<String>,
}

impl Near {
    pub fn new(session: &TsSession) -> Near {
        let mut near = Near {
            beside: HashMap::new(),
            below: HashMap::new(),
            stems: session.modules.iter().map(|m| stem(&m.path)).collect(),
        };
        for (i, m) in session.modules.iter().enumerate() {
            let dir = m.path.parent().unwrap_or(Path::new(""));
            near.beside.entry(dir.to_path_buf()).or_insert(i);
            for d in dir.ancestors() {
                near.below.entry(d.to_path_buf()).or_insert(i);
            }
        }
        near
    }
}

impl TsSession {
    /// The module at exactly `path` from `dir`, build output mapped to its source: no disk access.
    fn listed(&self, dir: &Path, path: &str) -> Option<LocalId> {
        match self.classify(self.base(), &normalize(&dir.join(path)), "./entry", None) {
            Resolution::Internal { module, .. } => Some(module),
            _ => None,
        }
    }

    /// The module at `path` from directory `dir` (both project-relative), build output mapped to
    /// its source and a missing extension filled in.
    pub fn at(&self, dir: &Path, path: &str) -> Option<LocalId> {
        if let Some(module) = self.listed(dir, path) {
            return Some(module);
        }
        let rel = normalize(&dir.join(path));
        let name = rel.file_name()?.to_str()?;
        let parent = rel.parent().unwrap_or(Path::new(""));
        let r = self
            .base()
            .plain
            .resolve(self.root.join(parent), &format!("./{name}"))
            .ok()?;
        match self.classify(self.base(), r.path(), "./entry", None) {
            Resolution::Internal { module, .. } => Some(module),
            _ => None,
        }
    }

    /// The module a file's text names by path: from the file's directory, else the root, else the
    /// one package that has it.
    pub fn named(&self, near: &Near, conventions: &Conventions, file: &Path, path: &str) -> Option<LocalId> {
        let dir = file.parent().unwrap_or(Path::new(""));
        self.at(dir, path).or_else(|| self.at(Path::new(""), path)).or_else(|| {
            if !near.stems.contains(&stem(Path::new(path))) {
                return None;
            }
            let found: BTreeSet<LocalId> = conventions.packages().filter_map(|p| self.listed(p, path)).collect();
            (found.len() == 1).then(|| found.first().copied()).flatten()
        })
    }

    /// Resolve `spec` as an import written in `file`, which is not a module.
    pub fn resolve_outside(&self, near: &Near, file: &Path, spec: &str) -> Resolution {
        if let Ok(r) = self.base().resolve_file(&self.root.join(file), spec) {
            return self.classify(self.base(), r.path(), spec, None);
        }
        let dir = file.parent().unwrap_or(Path::new(""));
        let owner = dir.ancestors().find(|d| self.manifests.contains_key(*d));
        let neighbour = near.beside.get(dir).or_else(|| near.below.get(owner?)).copied();
        if let Some(r) = neighbour.and_then(|n| self.resolve_from(self.base(), n, spec).ok()) {
            return self.classify(self.base(), r.path(), spec, None);
        }
        if let Some(module) = self.framework_alias(file, spec) {
            return Resolution::Internal { module, symbol: None };
        }
        if is_bare(spec) {
            return self.workspace_resolve(self.base(), spec, None);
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
