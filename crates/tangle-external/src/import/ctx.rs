//! What a reader may ask about the repository.

use super::found::{What, already, not_carried};
use super::places::is_live_name;
use crate::owned::requires_python;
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
            Some(f) if is_live_name(&f) => already("it is read on its own"),
            Some(_) => already("it is read beneath this config"),
            None => not_carried("it is not a file git shows here, so what it sets was not read: import it by hand"),
        }
    }

    pub fn base_file(&self, name: &str) -> Option<PathBuf> {
        let rel = normalize(&Path::new(self.dir).join(name));
        self.files.contains(rel.as_path()).then_some(rel)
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
