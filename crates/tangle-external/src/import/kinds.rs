//! The tools whose configs are read, and where each keeps one.

use super::chain::Layer;
use super::ctx::Ctx;
use super::found::Found;
use super::places::{self, Places};
use super::{biome, outside, prettier, python, ruff, rust, ty};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

type Reader = fn(&Ctx<'_>, &Value) -> Vec<Found>;

/// One tool's configs.
pub struct Kind {
    pub name: &'static str,
    /// The tool tangle runs in its place.
    pub runs: &'static str,
    /// Whether `tangle sync` writes a config in this one's place.
    pub synced: bool,
    /// Where one lives, the tool's own order: a file name, and the table inside a manifest.
    pub places: Places,
    pub read: Reader,
}

pub const KINDS: &[Kind] = &[
    Kind {
        name: "ruff",
        runs: "ruff",
        synced: true,
        places: places::RUFF,
        read: ruff::read,
    },
    Kind {
        name: "biome",
        runs: "biome",
        synced: true,
        places: places::BIOME,
        read: biome::read,
    },
    Kind {
        name: "ty",
        runs: "ty",
        synced: true,
        places: places::TY,
        read: ty::read,
    },
    Kind {
        name: "rustfmt",
        runs: "rustfmt",
        synced: true,
        places: places::RUSTFMT,
        read: rust::rustfmt,
    },
    Kind {
        name: "clippy",
        runs: "clippy",
        synced: true,
        places: places::CLIPPY,
        read: rust::clippy,
    },
    Kind {
        name: "black",
        runs: "ruff",
        synced: false,
        places: places::BLACK,
        read: python::black,
    },
    Kind {
        name: "isort",
        runs: "ruff",
        synced: false,
        places: places::ISORT,
        read: python::isort,
    },
    Kind {
        name: "prettier",
        runs: "biome",
        synced: false,
        places: places::PRETTIER,
        read: prettier::read,
    },
    Kind {
        name: "actionlint",
        runs: "actionlint",
        synced: false,
        places: places::ACTIONLINT,
        read: outside::actionlint,
    },
    Kind {
        name: "squawk",
        runs: "squawk",
        synced: false,
        places: places::SQUAWK,
        read: outside::squawk,
    },
];

/// One live config.
pub struct Chain {
    pub kind: &'static Kind,
    /// Its directory, root-relative.
    pub dir: String,
    /// The config, then the bases it extends, then what the tool reads beneath them.
    pub layers: Vec<Layer>,
}

impl Chain {
    /// Whether it is only what a tool does unasked.
    pub fn is_default(&self) -> bool {
        let found = &self.layers[0].found;
        !found.is_empty() && found.iter().all(|f| f.key.is_empty() && f.item.is_some())
    }
}

/// Everything found, before configs are weighed against each other.
#[derive(Default)]
pub struct Sources {
    /// From the root down.
    pub chains: Vec<Chain>,
    /// Files that were not read, and why.
    pub unread: Vec<(PathBuf, String)>,
    /// Base configs that could not be read.
    pub failed: BTreeSet<PathBuf>,
    /// Files tangle does not read whose tool does not either, and why.
    pub shadowed: BTreeMap<PathBuf, String>,
    /// The tool and directory of each config that could not be read, which its tool may still do.
    pub blocked: Vec<(&'static str, String)>,
}
