//! Where each tool keeps its config, in the order it looks.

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
    ("package.yaml", &["prettier"]),
    (".prettierrc", &[]),
    (".prettierrc.json", &[]),
    (".prettierrc.yaml", &[]),
    (".prettierrc.yml", &[]),
    (".prettierrc.toml", &[]),
];
pub const ACTIONLINT: Places = &[("actionlint.yaml", &[]), ("actionlint.yml", &[])];
pub const SQUAWK: Places = &[(".squawk.toml", &[])];
