//! Where each tool keeps its config, in the order it looks.

use std::path::Path;

/// File names, each with the table it is inside a manifest (empty when the file is the config).
pub type Places = &'static [(&'static str, &'static [&'static str])];

pub const RUFF: Places = &[
    (".ruff.toml", &[]),
    ("ruff.toml", &[]),
    ("pyproject.toml", &["tool", "ruff"]),
];
pub const BIOME: Places = &[
    ("biome.json", &[]),
    ("biome.jsonc", &[]),
    (".biome.json", &[]),
    (".biome.jsonc", &[]),
];
pub const TY: Places = &[("ty.toml", &[]), ("pyproject.toml", &["tool", "ty"])];
pub const RUSTFMT: Places = &[(".rustfmt.toml", &[]), ("rustfmt.toml", &[])];
pub const CLIPPY: Places = &[(".clippy.toml", &[]), ("clippy.toml", &[])];
pub const BLACK: Places = &[("pyproject.toml", &["tool", "black"])];
pub const ISORT: Places = &[("pyproject.toml", &["tool", "isort"])];
pub const PRETTIER: Places = &[
    ("package.json", &["prettier"]),
    (".prettierrc", &[]),
    (".prettierrc.json", &[]),
    (".prettierrc.yaml", &[]),
    (".prettierrc.yml", &[]),
    (".prettierrc.toml", &[]),
];
pub const ACTIONLINT: Places = &[("actionlint.yaml", &[]), ("actionlint.yml", &[])];
pub const SQUAWK: Places = &[(".squawk.toml", &[])];

const ALL: &[Places] = &[
    RUFF, BIOME, TY, RUSTFMT, CLIPPY, BLACK, ISORT, PRETTIER, ACTIONLINT, SQUAWK,
];

/// Whether a tool finds a file of this name by itself.
pub fn is_live_name(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    ALL.iter()
        .flat_map(|p| p.iter())
        .any(|(n, table)| *n == name && table.is_empty())
}
