//! Configs tangle recognizes but does not read, each with what to do about it, and the ones that
//! stay where they are because the tool still reads them.

use std::path::{Path, PathBuf};

const FLAKE8: &str = "Ruff runs these rules, all of them unless `only` in [external.ruff] names some: exempt a finding with a \
cited [[exemptions]] entry";
const PRETTIER_PROGRAM: &str =
    "it is a program, which tangle does not run: write its options to [external.biome.format]";
const OUTSIDE: &str = "tangle runs this tool with every check on, without this file: exempt a finding with a cited \
[[exemptions]] entry";

/// File names, and why each is not read.
const NAMES: &[(&[&str], &str)] = &[
    (&[".flake8", ".pylintrc", "pylintrc"], FLAKE8),
    (
        &[".isort.cfg"],
        "write its known packages to [external.ruff.rule-options.isort]",
    ),
    (
        &[".prettierignore"],
        "exempt the files from `biome/format` with a cited [[exemptions]] entry",
    ),
    (
        &[".prettierrc.json5"],
        "tangle does not read JSON5: write its options to [external.biome.format]",
    ),
    (
        &[
            ".hadolint.yaml",
            ".hadolint.yml",
            ".shellcheckrc",
            "shellcheckrc",
            ".checkov.yaml",
            ".checkov.yml",
            ".tflint.hcl",
            ".kube-linter.yaml",
            ".kube-linter.yml",
            "zizmor.yml",
            "zizmor.yaml",
            "osv-scanner.toml",
        ],
        OUTSIDE,
    ),
];

/// Whether a file name is of a Prettier config that is a program.
fn is_program(name: &str) -> bool {
    [".prettierrc.", "prettier.config."]
        .iter()
        .find_map(|p| name.strip_prefix(p))
        .is_some_and(|e| ["js", "cjs", "mjs", "ts", "cts", "mts"].contains(&e))
}

/// Whether `rel` is a Prettier config that is not read.
pub fn is_unread_prettier(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    is_program(name) || name == ".prettierrc.json5"
}

/// Why `rel` is not read, when it is a config tangle recognizes.
pub fn unread(root: &Path, rel: &Path) -> Option<&'static str> {
    let name = rel.file_name()?.to_str()?;
    if is_program(name) {
        return Some(PRETTIER_PROGRAM);
    }
    if ["setup.cfg", "tox.ini"].contains(&name) {
        let text = std::fs::read_to_string(root.join(rel)).ok()?;
        let lints = |l: &str| {
            ["[flake8", "[isort", "[pylint"]
                .iter()
                .any(|s| l.trim_start().starts_with(s))
        };
        return text.lines().any(lints).then_some(FLAKE8);
    }
    NAMES
        .iter()
        .find(|(names, _)| names.contains(&name))
        .map(|(_, why)| *why)
}

/// The configs tangle reads in place: `eslint.config.*` and `tsconfig*.json`.
pub fn stays(files: &[PathBuf]) -> Vec<PathBuf> {
    let read = |name: &str| {
        name.starts_with("eslint.config.")
            || (name.starts_with("tsconfig") && Path::new(name).extension().is_some_and(|e| e == "json"))
    };
    files
        .iter()
        .filter(|f| f.file_name().and_then(|n| n.to_str()).is_some_and(read))
        .cloned()
        .collect()
}
