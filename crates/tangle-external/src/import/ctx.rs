//! What a reader may ask about the repository.

use super::found::{What, already, not_carried};
use super::walk::strings;
use crate::owned::requires_python;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tangle_core::project::normalize;

/// What a reader may ask about the repository.
pub struct Ctx<'a> {
    pub root: &'a Path,
    pub files: &'a BTreeSet<&'a Path>,
    /// The config's directory, root-relative.
    pub dir: &'a str,
    /// Whether Biome's formatter is on in this config.
    pub formats: bool,
    /// Base configs that could not be read.
    pub failed: &'a BTreeSet<PathBuf>,
    pub tsc: bool,
    pub domains: &'a BTreeSet<&'static str>,
}

impl Ctx<'_> {
    /// What becomes of a config's `extends`.
    pub fn base(&self, name: &str) -> What {
        if name == "//" {
            return already("the root config is read on its own");
        }
        match self.base_file(name) {
            Some(f) if self.failed.contains(&f) => {
                not_carried("it could not be read, so what it sets is not imported: import it by hand")
            }
            Some(_) => already("it is read beneath this config"),
            None => not_carried("it is not a file git shows here, so what it sets was not read: import it by hand"),
        }
    }

    pub fn base_file(&self, name: &str) -> Option<PathBuf> {
        let rel = normalize(&Path::new(self.dir).join(name));
        self.files.contains(rel.as_path()).then_some(rel)
    }

    /// Whether tangle looks for first-party packages in each of Ruff's `src` directories itself.
    pub fn finds_packages(&self, src: &Value) -> bool {
        let projects = self
            .files
            .iter()
            .filter(|f| f.ends_with("pyproject.toml"))
            .filter_map(|f| f.parent());
        let roots: BTreeSet<&Path> = projects.chain([Path::new("")]).collect();
        strings(src).iter().all(|d| {
            let dir = normalize(&Path::new(self.dir).join(d));
            roots.iter().any(|r| dir == *r || dir == r.join("src"))
        })
    }

    /// A Python version setting (`py311`, `3.11`): tangle's comes from `requires-python`.
    pub fn python(&self, version: &str) -> What {
        let digits = version.trim_start_matches("py").replacen('.', "", 1);
        let floor = requires_python(&self.root.join(self.dir)).map(|(major, minor)| format!("{major}{minor}"));
        if floor.as_deref() == Some(digits.as_str()) {
            already("it equals requires-python")
        } else {
            not_carried("the Python version comes from requires-python in pyproject.toml: set it there")
        }
    }
}

/// Facts about the repository the readers need.
pub struct Repo<'a> {
    pub root: &'a Path,
    pub files: BTreeSet<&'a Path>,
    pub tsc: bool,
    pub domains: BTreeSet<&'static str>,
}
