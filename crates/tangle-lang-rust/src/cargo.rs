//! Reads `Cargo.toml` manifests directly (no `cargo` binary needed at analysis time).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tangle_core::Project;

/// A Cargo package found in the project.
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    /// Library crate identifier (`[lib] name`, or the package name with `-` → `_`).
    pub lib_ident: String,
    /// Extern crate identifier used in code → depended-on package name.
    pub deps: BTreeMap<String, String>,
    pub targets: Vec<Target>,
}

#[derive(Debug, Clone)]
pub struct Target {
    /// Crate identifier as seen from inside the crate (used for display).
    pub ident: String,
    pub root: PathBuf,
    pub is_lib: bool,
}

fn ident(name: &str) -> String {
    name.replace('-', "_")
}

/// Normalize `a/./b/../c` to `a/c` without touching the filesystem.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn collect_deps(table: &toml::Table, deps: &mut BTreeMap<String, String>) {
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(toml::Value::Table(t)) = table.get(key) {
            for (dep_key, spec) in t {
                let package = spec
                    .get("package")
                    .and_then(|p| p.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| dep_key.clone());
                deps.insert(ident(dep_key), package);
            }
        }
    }
}

/// Discover every package whose manifest is a listed project file.
pub fn discover(project: &Project) -> Vec<Package> {
    let mut packages = Vec::new();
    for manifest in project
        .files()
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
    {
        let Ok(text) = project.read(manifest) else { continue };
        let Ok(table) = text.parse::<toml::Table>() else {
            continue;
        };
        let Some(pkg) = table.get("package").and_then(|p| p.as_table()) else {
            continue;
        };
        let Some(name) = pkg.get("name").and_then(|n| n.as_str()) else {
            continue;
        };
        let dir = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
        let has = |rel: &Path| project.contains(&normalize(&dir.join(rel)));

        let mut deps = BTreeMap::new();
        collect_deps(&table, &mut deps);
        if let Some(toml::Value::Table(targets)) = table.get("target") {
            for cfg in targets.values() {
                if let Some(t) = cfg.as_table() {
                    collect_deps(t, &mut deps);
                }
            }
        }

        let lib = table.get("lib").and_then(|l| l.as_table());
        let lib_ident = ident(lib.and_then(|l| l.get("name")).and_then(|n| n.as_str()).unwrap_or(name));
        let mut targets = Vec::new();
        let push = |ident: String, rel: PathBuf, is_lib: bool, targets: &mut Vec<Target>| {
            let root = normalize(&dir.join(&rel));
            if project.contains(&root) && !targets.iter().any(|t: &Target| t.root == root) {
                targets.push(Target { ident, root, is_lib });
            }
        };

        let lib_path = lib
            .and_then(|l| l.get("path"))
            .and_then(|p| p.as_str())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("src/lib.rs"));
        push(lib_ident.clone(), lib_path, true, &mut targets);

        if let Some(toml::Value::Array(bins)) = table.get("bin") {
            for bin in bins {
                let bin_name = bin.get("name").and_then(|n| n.as_str()).unwrap_or(name);
                let path = bin
                    .get("path")
                    .and_then(|p| p.as_str())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(format!("src/bin/{bin_name}.rs")));
                push(ident(bin_name), path, false, &mut targets);
            }
        }
        if has(Path::new("src/main.rs")) {
            push(ident(name), PathBuf::from("src/main.rs"), false, &mut targets);
        }
        // Auto-discovered targets: src/bin, tests, examples, benches.
        for auto_dir in ["src/bin", "tests", "examples", "benches"] {
            let base = normalize(&dir.join(auto_dir));
            for f in project.files() {
                let Ok(rest) = f.strip_prefix(&base) else { continue };
                let comps: Vec<_> = rest.components().collect();
                let target = match comps.len() {
                    1 if rest.extension().is_some_and(|e| e == "rs") => {
                        rest.file_stem().map(|s| s.to_string_lossy().into_owned())
                    }
                    2 if rest.file_name().is_some_and(|n| n == "main.rs") => {
                        rest.parent().map(|p| p.to_string_lossy().into_owned())
                    }
                    _ => None,
                };
                if let Some(t) = target {
                    let rel = f.strip_prefix(&dir).unwrap_or(f).to_path_buf();
                    push(ident(&t), rel, false, &mut targets);
                }
            }
        }

        packages.push(Package {
            name: name.to_string(),
            lib_ident,
            deps,
            targets,
        });
    }
    packages
}
