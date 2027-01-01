//! What `tangle sync` writes for the tools tangle owns, and `external-config`: every lint-config
//! file or repository install of those tools that disagrees with what `tangle check` runs.

use crate::catalog;
use crate::owned::{Exempted, Form, exemptions, segment_globs};
use crate::tools::Tool;
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tangle_core::Config;

/// The tools tangle owns.
pub const OWNED: &[&str] = &["ruff", "ty", "biome", "oxlint", "clippy", "rustfmt"];

/// The language linters tangle owns: run from its catalog under the configs it writes.
pub const OWNED_TOOLS: &[Tool] = &[
    Tool {
        name: "biome",
        family: "biome/",
        summary: "Biome's lint, format and assist diagnostics: every stable rule, under the config tangle writes",
        plan: crate::biome::plan,
        scope: crate::biome::scope,
        directives: &crate::directives::BIOME,
    },
    Tool {
        name: "oxlint",
        family: "oxlint/",
        summary: "oxlint's type-aware TypeScript rules: every stable one, under the config tangle writes",
        plan: crate::oxlint::plan,
        scope: crate::oxlint::scope,
        directives: &crate::directives::OXLINT,
    },
    Tool {
        name: "ruff",
        family: "ruff/",
        summary: "Ruff lint and format problems: every stable rule unless `only` names some, under the config tangle writes",
        plan: crate::ruff::plan,
        scope: crate::ruff::scope,
        directives: &crate::directives::RUFF,
    },
    Tool {
        name: "clippy",
        family: "clippy/",
        summary: "Clippy and rustc warnings, all targets, with clippy::all and clippy::pedantic: every warning a finding",
        plan: crate::rust::clippy,
        scope: crate::rust::clippy_scope,
        directives: &crate::directives::CLIPPY,
    },
    Tool {
        name: "rustfmt",
        family: "rustfmt/",
        summary: "Rust files rustfmt would change, under the config tangle writes",
        plan: crate::rust::rustfmt,
        scope: crate::rust::rustfmt_scope,
        directives: &crate::directives::RUSTFMT,
    },
    Tool {
        name: "ty",
        family: "ty/",
        summary: "ty type errors: every rule at error, under the config tangle writes",
        plan: crate::ty::plan,
        scope: crate::ty::scope,
        directives: &crate::directives::TY,
    },
];

/// What `tangle sync` writes: each file (project-relative) and its content, and the exemptions
/// no synced file can carry, as `(tool, exemption)`.
#[derive(Debug, Default)]
pub struct SyncPlan {
    pub files: Vec<(PathBuf, String)>,
    pub inexpressible: Vec<(String, Exempted)>,
    /// tangle `exclude` globs no tool config can carry: editors would lint those files.
    pub inexpressible_excludes: Vec<(String, &'static str)>,
}

/// The synced configs for every enabled tool tangle owns.
pub fn sync_plan(root: &Path, config: &Config, files: &[PathBuf]) -> Result<SyncPlan> {
    let config = &crate::detect::resolve(config, root, files)?.config;
    let mut plan = SyncPlan::default();
    for (tool, table) in &config.external {
        let exempted = exemptions(config, root, tool);
        let left_out: Vec<&Exempted> = match tool.as_str() {
            "ruff" => {
                let text = crate::ruff::config(root, files, table, &config.exclude, &exempted, Form::Sync)?;
                plan.files.push(("ruff.toml".into(), text));
                crate::ruff::inexpressible(&exempted)
            }
            "ty" => {
                for r in crate::ty::roots(table)? {
                    let text = crate::ty::config(root, &r, &config.exclude, &exempted, Form::Sync)?;
                    plan.files
                        .push((Path::new(r.trim_start_matches("./")).join("ty.toml"), text));
                }
                exempted
                    .iter()
                    .filter(|e| segment_globs(&e.glob, true).is_none())
                    .collect()
            }
            "biome" => {
                let deps = crate::biome::dependencies(root, files);
                let tsc = config.external.contains_key("tsc");
                let dictated = crate::dictated::Dictated::load(root, files).overrides;
                let text = crate::biome::config(table, &deps, tsc, &dictated, &config.exclude, &exempted, Form::Sync)?;
                plan.files.push(("biome.jsonc".into(), text));
                crate::biome::inexpressible(&exempted)
            }
            "oxlint" => {
                let text = crate::oxlint::config(&config.exclude, &exempted, Form::Sync)?;
                plan.files.push((".oxlintrc.json".into(), text));
                crate::oxlint::inexpressible(&exempted)
            }
            // Neither has a per-path config: their exemptions stay CI-only, like inline
            // `tangle: allow` comments.
            "clippy" => {
                plan.files
                    .push(("clippy.toml".into(), crate::rust::clippy_config(table, Form::Sync)?));
                Vec::new()
            }
            "rustfmt" => {
                plan.files
                    .push(("rustfmt.toml".into(), crate::rust::rustfmt_config(table, Form::Sync)?));
                Vec::new()
            }
            _ => Vec::new(),
        };
        plan.inexpressible
            .extend(left_out.into_iter().map(|e| (tool.clone(), e.clone())));
    }
    // Ruff, ty and oxlint take `?` and `[...]`; Biome takes neither.
    let on = |t: &str| config.external.contains_key(t);
    let classes = on("ruff") || on("ty") || on("oxlint");
    plan.inexpressible_excludes = config
        .exclude
        .iter()
        .filter(|_| !plan.files.is_empty())
        .filter_map(|g| {
            let tool = if classes && segment_globs(g, true).is_none() {
                "Ruff, ty, Biome or oxlint"
            } else if on("biome") && segment_globs(g, false).is_none() {
                "Biome"
            } else {
                return None;
            };
            Some((g.clone(), tool))
        })
        .collect();
    for (path, _) in &mut plan.files {
        // `./ty.toml` is `ty.toml`.
        *path = path
            .components()
            .filter(|c| *c != std::path::Component::CurDir)
            .collect();
    }
    Ok(plan)
}

/// One `external-config` problem: the file it is about and what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigProblem {
    pub file: PathBuf,
    pub message: String,
    /// Distinguishes two problems in one file, for the fingerprint.
    pub key: String,
}

/// The README section that moved a tool's config into tangle.toml.
fn upgrading(tool: &str) -> &'static str {
    match tool {
        "clippy" | "rustfmt" => "README, \"Upgrading to 2.0\"",
        "oxlint" => "README, \"Upgrading to 6.0\"",
        _ => "README, \"Upgrading to 1.0\"",
    }
}

/// Every `external-config` problem for the enabled tools tangle owns.
pub fn config_problems(root: &Path, config: &Config, files: &[PathBuf]) -> Result<Vec<ConfigProblem>> {
    let enabled: Vec<&str> = OWNED
        .iter()
        .copied()
        .filter(|t| config.external.contains_key(*t))
        .collect();
    if enabled.is_empty() {
        return Ok(Vec::new());
    }
    let plan = sync_plan(root, config, files)?;
    let mut out = drift(root, &plan, &enabled);
    let synced: BTreeSet<&Path> = plan.files.iter().map(|(p, _)| p.as_path()).collect();
    for rel in files {
        let Some(name) = rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !synced.contains(rel.as_path()) {
            out.extend(foreign(rel, name, &enabled));
        }
        match name {
            "pyproject.toml" => out.extend(pyproject(root, rel, &enabled)),
            "package.json" => out.extend(package_json(root, rel, &enabled)),
            _ => {}
        }
    }
    out.extend(plan.inexpressible_excludes.iter().map(|(g, tool)| ConfigProblem {
        file: PathBuf::from("tangle.toml"),
        message: format!(
            "the exclude {g:?} cannot be written into the synced config ({tool} cannot express its glob), so editors still lint what it excludes: rewrite the glob"
        ),
        key: format!("inexpressible-exclude:{g}"),
    }));
    out.extend(plan.inexpressible.iter().map(|(tool, e)| ConfigProblem {
        file: PathBuf::from("tangle.toml"),
        message: format!(
            "the exemption of `{tool}/{}` for {:?} cannot be written into {tool}'s synced config (its glob or rule is not one {tool} can express), so editors still show it: rewrite the glob",
            e.code, e.glob
        ),
        key: format!("inexpressible:{tool}/{}:{}", e.code, e.glob),
    }));
    Ok(out)
}

/// The oxlint config `tangle sync` writes.
const OXLINTRC: &str = ".oxlintrc.json";

/// A synced file that differs from what `tangle sync` writes. An oxlint config tangle never wrote is
/// the repository's own, which `tangle sync` would overwrite.
fn drift(root: &Path, plan: &SyncPlan, enabled: &[&str]) -> Vec<ConfigProblem> {
    plan.files
        .iter()
        .filter_map(|(path, want)| {
            let have = std::fs::read_to_string(root.join(path)).ok().filter(|have| have != want)?;
            let own = (path == Path::new(OXLINTRC) && !have.contains(crate::owned::GENERATED))
                .then(|| foreign(path, OXLINTRC, enabled))
                .flatten();
            Some(own.unwrap_or_else(|| ConfigProblem {
                file: path.clone(),
                message: "differs from what `tangle sync` writes: move any setting it carries into tangle.toml, then run `tangle sync`".into(),
                key: "drift".into(),
            }))
        })
        .collect()
}

/// A tool config file `tangle sync` would not write.
fn foreign(rel: &Path, name: &str, enabled: &[&str]) -> Option<ConfigProblem> {
    let tool = match name {
        "ruff.toml" | ".ruff.toml" => "ruff",
        "ty.toml" => "ty",
        "biome.json" | "biome.jsonc" => "biome",
        ".oxlintrc.json" | ".oxlintrc.jsonc" | "oxlint.config.ts" => "oxlint",
        "clippy.toml" | ".clippy.toml" => "clippy",
        "rustfmt.toml" | ".rustfmt.toml" => "rustfmt",
        _ => return None,
    };
    let what = if tool == "oxlint" {
        "turn each rule it switches off for some files into a cited [[exemptions]] entry, delete it, and run `tangle sync`; or, to keep an oxlint of your own (other rules, `jsPlugins`), set [external.oxlint] `enabled = false` with a cited reason".to_string()
    } else {
        format!(
            "move its settings into [external.{tool}] or cited [[exemptions]] (`tangle import` does), delete it, and run `tangle sync`"
        )
    };
    enabled.contains(&tool).then(|| ConfigProblem {
        file: rel.to_path_buf(),
        message: format!(
            "tangle runs {tool} under the config it writes and does not read this file: {what} ({})",
            upgrading(tool)
        ),
        key: "foreign".into(),
    })
}

/// `[tool.ruff]` / `[tool.ty]` tables, and a uv-locked Ruff or ty at another version.
fn pyproject(root: &Path, rel: &Path, enabled: &[&str]) -> Vec<ConfigProblem> {
    let Some(doc) = std::fs::read_to_string(root.join(rel))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
    else {
        return Vec::new();
    };
    let dir = root.join(rel.parent().unwrap_or(Path::new("")));
    let mut out = Vec::new();
    for tool in ["ruff", "ty"].into_iter().filter(|t| enabled.contains(t)) {
        if doc.get("tool").and_then(|t| t.get(tool)).is_some() {
            out.push(ConfigProblem {
                file: rel.to_path_buf(),
                message: format!(
                    "[tool.{tool}] is not read: tangle runs {tool} under the config it writes; move its settings into [external.{tool}] or cited [[exemptions]] (`tangle import` does) and remove the table ({})",
                    upgrading(tool)
                ),
                key: format!("tool.{tool}"),
            });
        }
        if declares(&doc, tool) {
            out.extend(crate::install::uv_lock_version(root, &dir, tool).and_then(|locked| skew(rel, tool, &locked)));
        }
    }
    out
}

/// The npm packages of the tools tangle owns: each with the tool that must be enabled and the
/// catalog's name for it.
const NPM: [(&str, &str, &str); 3] = [
    ("@biomejs/biome", "biome", "biome"),
    ("oxlint", "oxlint", "oxlint"),
    ("oxlint-tsgolint", "oxlint", "tsgolint"),
];

/// A lockfile-recorded install of an enabled tool at another version.
fn package_json(root: &Path, rel: &Path, enabled: &[&str]) -> Vec<ConfigProblem> {
    let Some(json) = std::fs::read_to_string(root.join(rel))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return Vec::new();
    };
    let dir = root.join(rel.parent().unwrap_or(Path::new("")));
    NPM.iter()
        .filter(|(package, tool, _)| {
            enabled.contains(tool)
                && ["dependencies", "devDependencies", "optionalDependencies"]
                    .iter()
                    .any(|s| json[s].get(package).is_some())
        })
        .filter_map(|(package, _, pinned)| skew(rel, pinned, &crate::install::npm_lock_version(root, &dir, package)?))
        .collect()
}

/// The package names a requirement list declares.
fn requirement_names(v: Option<&toml::Value>) -> Vec<String> {
    let lists: Vec<&toml::value::Array> = match v {
        Some(toml::Value::Array(a)) => vec![a],
        Some(toml::Value::Table(t)) => t.values().filter_map(|v| v.as_array()).collect(),
        _ => Vec::new(),
    };
    lists
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
        .map(|s| {
            s.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
                .next()
                .unwrap_or("")
                .to_lowercase()
        })
        .collect()
}

/// Whether a `pyproject.toml` declares `tool` as a dependency anywhere.
fn declares(doc: &toml::Table, tool: &str) -> bool {
    let project = doc.get("project");
    let tool_table = doc.get("tool");
    let poetry = tool_table.and_then(|t| t.get("poetry"));
    // Poetry lists dependencies as table keys: `[tool.poetry.dependencies]`,
    // `[tool.poetry.dev-dependencies]` and `[tool.poetry.group.<name>.dependencies]`.
    let mut poetry_tables: Vec<&toml::Value> = ["dependencies", "dev-dependencies"]
        .iter()
        .filter_map(|k| poetry?.get(*k))
        .collect();
    if let Some(groups) = poetry.and_then(|p| p.get("group")).and_then(|g| g.as_table()) {
        poetry_tables.extend(groups.values().filter_map(|g| g.get("dependencies")));
    }
    let in_poetry = poetry_tables
        .iter()
        .filter_map(|t| t.as_table())
        .any(|t| t.keys().any(|k| k.eq_ignore_ascii_case(tool)));
    in_poetry
        || [
            requirement_names(project.and_then(|p| p.get("dependencies"))),
            requirement_names(project.and_then(|p| p.get("optional-dependencies"))),
            requirement_names(doc.get("dependency-groups")),
            requirement_names(
                tool_table
                    .and_then(|t| t.get("uv"))
                    .and_then(|u| u.get("dev-dependencies")),
            ),
        ]
        .iter()
        .flatten()
        .any(|n| n == tool)
}

fn skew(rel: &Path, tool: &str, locked: &str) -> Option<ConfigProblem> {
    let pinned = catalog::catalog().tools.get(tool).map(|p| p.version.as_str())?;
    (locked != pinned).then(|| ConfigProblem {
        file: rel.to_path_buf(),
        message: format!(
            "the repository installs {tool} {locked}, but tangle runs {tool} {pinned}: editors and scripts using the repository's install disagree with `tangle check`; remove the dependency and point editors at the binary `tangle tools list` shows, or pin {pinned}"
        ),
        key: format!("skew:{tool}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_requirements_are_read_by_name() {
        let doc: toml::Table = toml::from_str(
            "[project]\ndependencies = [\"httpx>=0.27\"]\n[dependency-groups]\ndev = [\"ruff==0.9.1\", \"pytest\"]\n",
        )
        .unwrap();
        assert!(declares(&doc, "ruff"));
        assert!(declares(&doc, "httpx"));
        assert!(!declares(&doc, "ty"));
        let uv: toml::Table = toml::from_str("[tool.uv]\ndev-dependencies = [\"ty>=0.0.1\"]\n").unwrap();
        assert!(declares(&uv, "ty"));
        let poetry: toml::Table = toml::from_str("[tool.poetry.group.dev.dependencies]\nruff = \"^0.9\"\n").unwrap();
        assert!(declares(&poetry, "ruff"));
        assert!(foreign(Path::new("svc/.ruff.toml"), ".ruff.toml", &["ruff"]).is_some());
        assert!(foreign(Path::new("biome.json"), "biome.json", &["ruff"]).is_none());
    }
}
