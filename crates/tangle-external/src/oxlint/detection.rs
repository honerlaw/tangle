//! Which projects oxlint runs on.

use super::config::projects;
use super::walk::Found;
use crate::install;
use crate::paths::{normalize, slash};
use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The first TypeScript whose defaults are the ones tsgolint applies (`types: []`, `strict`).
/// Under an earlier one, `process` has no type for tsgolint and every use of it is a false
/// `no-unsafe-*` finding.
pub const SINCE: u32 = 6;

/// Give oxlint its projects: the ones its section names, or the tsc projects it can judge.
/// `would_have` gives the tsc projects where tsc is switched off. Returns the ones left out.
///
/// # Errors
///
/// When the section cannot be read, or names a project tsgolint would never find.
pub fn assign(
    external: &mut BTreeMap<String, toml::Table>,
    detected: &mut BTreeMap<String, PathBuf>,
    root: &Path,
    files: &[PathBuf],
    would_have: impl FnOnce() -> Vec<String>,
) -> Result<Vec<(String, String)>> {
    if let Some(table) = external.get("oxlint") {
        let named = projects(table)?;
        if table.contains_key("projects") {
            check_findable(root, files, &named)?;
            return Ok(Vec::new());
        }
    }
    let listed = |t: &toml::Table| -> Vec<String> {
        let projects = t.get("projects").and_then(toml::Value::as_array);
        projects
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_string))
            .collect()
    };
    let projects = external.get("tsc").map_or_else(would_have, listed);
    let found = detect(root, files, &projects);
    match found.projects.first() {
        // A section that names no project has nothing to run on.
        None => {
            external.remove("oxlint");
        }
        Some(first) => {
            detected.insert("oxlint".into(), first.into());
            let projects: Vec<toml::Value> = found.projects.into_iter().map(Into::into).collect();
            external
                .entry("oxlint".into())
                .or_default()
                .insert("projects".into(), projects.into());
        }
    }
    Ok(found.skipped)
}

/// The tsc projects oxlint can judge, and the ones it cannot, each with why.
#[derive(Debug, Default, PartialEq, Eq)]
struct Detected {
    projects: Vec<String>,
    skipped: Vec<(String, String)>,
}

/// Which of tsc's `projects` oxlint runs on by itself.
fn detect(root: &Path, files: &[PathBuf], projects: &[String]) -> Detected {
    let findable = findable(root, files);
    let mut out = Detected::default();
    for p in projects {
        let p = slash(&normalize(Path::new(p)));
        let why = if findable.contains(&p) {
            too_old(root, &p)
        } else {
            Some("type-aware rules are found through tsconfig.json files, and none references it".to_string())
        };
        match why {
            None => out.projects.push(p),
            Some(why) => out.skipped.push((p, why)),
        }
    }
    out
}

/// A project `[external.oxlint] projects` names that tsgolint would never find.
///
/// # Errors
///
/// When there is one.
fn check_findable(root: &Path, files: &[PathBuf], projects: &[String]) -> Result<()> {
    let findable = findable(root, files);
    for p in projects {
        if !root.join(p).is_file() {
            bail!("[external.oxlint] project {p:?} is not a file");
        }
        if !findable.contains(p) {
            bail!(
                "[external.oxlint] project {p:?} is not a tsconfig.json and none references it: oxlint finds a file's project only through the tsconfig.json files above it"
            );
        }
    }
    Ok(())
}

/// Why the TypeScript a project locks is not one tsgolint agrees with.
fn too_old(root: &Path, project: &str) -> Option<String> {
    let dir = Path::new(project).parent()?;
    // The package a directory belongs to is the nearest one above it.
    let locked = dir
        .ancestors()
        .map(|d| root.join(d))
        .filter(|d| d.join("package.json").is_file())
        .find_map(|d| install::npm_lock_version(root, &d, "typescript"));
    let Some(version) = locked else {
        return Some(format!(
            "no lockfile records its TypeScript, and type-aware rules need {SINCE} or later"
        ));
    };
    let major = version.split('.').next().and_then(|m| m.parse::<u32>().ok());
    major
        .is_none_or(|m| m < SINCE)
        .then(|| format!("it locks TypeScript {version}, and type-aware rules need {SINCE} or later"))
}

/// Every project tsgolint can arrive at: each `tsconfig.json`, and what those reference.
fn findable(root: &Path, files: &[PathBuf]) -> BTreeSet<String> {
    files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "tsconfig.json"))
        .flat_map(|f| Found::read(root, &slash(f)).closure)
        .collect()
}
