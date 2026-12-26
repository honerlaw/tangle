//! The tools whose configs are read, and where each keeps one.

use super::ctx::Ctx;
use super::{Found, biome, outside, prettier, python, ruff, rust, ty};
use serde_json::Value;
use std::path::Path;

type Reader = fn(&Ctx<'_>, &Value) -> Vec<Found>;

/// One tool's configs.
pub struct Kind {
    pub name: &'static str,
    /// Whether `tangle sync` writes a config in this one's place.
    pub synced: bool,
    /// Where one lives, the tool's own order: a file name, and the table inside a manifest.
    pub places: &'static [(&'static str, &'static [&'static str])],
    pub read: Reader,
}

pub const KINDS: &[Kind] = &[
    Kind {
        name: "ruff",
        synced: true,
        places: &[
            (".ruff.toml", &[]),
            ("ruff.toml", &[]),
            ("pyproject.toml", &["tool", "ruff"]),
        ],
        read: ruff::read,
    },
    Kind {
        name: "biome",
        synced: true,
        places: &[
            ("biome.json", &[]),
            ("biome.jsonc", &[]),
            (".biome.json", &[]),
            (".biome.jsonc", &[]),
        ],
        read: biome::read,
    },
    Kind {
        name: "ty",
        synced: true,
        places: &[("ty.toml", &[]), ("pyproject.toml", &["tool", "ty"])],
        read: ty::read,
    },
    Kind {
        name: "rustfmt",
        synced: true,
        places: &[(".rustfmt.toml", &[]), ("rustfmt.toml", &[])],
        read: rust::rustfmt,
    },
    Kind {
        name: "clippy",
        synced: true,
        places: &[(".clippy.toml", &[]), ("clippy.toml", &[])],
        read: rust::clippy,
    },
    Kind {
        name: "black",
        synced: false,
        places: &[("pyproject.toml", &["tool", "black"])],
        read: python::black,
    },
    Kind {
        name: "isort",
        synced: false,
        places: &[("pyproject.toml", &["tool", "isort"])],
        read: python::isort,
    },
    Kind {
        name: "prettier",
        synced: false,
        places: &[
            ("package.json", &["prettier"]),
            (".prettierrc", &[]),
            (".prettierrc.json", &[]),
            (".prettierrc.yaml", &[]),
            (".prettierrc.yml", &[]),
            (".prettierrc.toml", &[]),
        ],
        read: prettier::read,
    },
    Kind {
        name: "actionlint",
        synced: false,
        places: &[("actionlint.yaml", &[]), ("actionlint.yml", &[])],
        read: outside::actionlint,
    },
    Kind {
        name: "squawk",
        synced: false,
        places: &[(".squawk.toml", &[])],
        read: outside::squawk,
    },
];

/// Whether a tool finds a file of this name by itself.
pub fn is_live_name(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    KINDS
        .iter()
        .flat_map(|k| k.places)
        .any(|(n, table)| *n == name && table.is_empty())
}
