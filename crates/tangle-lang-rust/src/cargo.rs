//! Reads `Cargo.toml` manifests directly (no `cargo` binary needed at analysis time).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tangle_core::Project;

/// A Cargo package found in the project.
#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    /// Library crate identifier (`[lib] name`, or the package name with `-` → `_`).
    pub lib_ident: String,
    pub deps: Vec<Dep>,
    pub targets: Vec<Target>,
}

/// One dependency declaration.
#[derive(Debug, Clone)]
pub struct Dep {
    /// The dependency key with `-` → `_`.
    pub key_ident: String,
    /// The depended-on package name.
    pub package: String,
    /// Renamed (`key = { package = "other" }`): code refers to it by `key_ident`.
    /// Otherwise code refers to it by the dependency's own library name.
    pub renamed: bool,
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

/// `[workspace.dependencies]` key → package name, merged across the project's workspaces.
type WorkspaceDeps = HashMap<String, String>;

fn dep_package(key: &str, spec: &toml::Value) -> String {
    spec.get("package")
        .and_then(|p| p.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| key.to_string())
}

fn collect_deps(table: &toml::Table, workspace: &WorkspaceDeps, deps: &mut Vec<Dep>) {
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(toml::Value::Table(t)) = table.get(section) else {
            continue;
        };
        for (key, spec) in t {
            let inherited = spec.get("workspace").and_then(|w| w.as_bool()) == Some(true);
            let package = if inherited && spec.get("package").is_none() {
                workspace.get(key).cloned().unwrap_or_else(|| key.clone())
            } else {
                dep_package(key, spec)
            };
            let renamed = package != *key;
            deps.push(Dep {
                key_ident: ident(key),
                package,
                renamed,
            });
        }
    }
}

/// Discover every package whose manifest is a listed project file.
pub fn discover(project: &Project) -> Vec<Package> {
    let manifests: Vec<(PathBuf, toml::Table)> = project
        .files()
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
        .filter_map(|m| {
            let text = project.read(m).ok()?;
            Some((m.clone(), text.parse::<toml::Table>().ok()?))
        })
        .collect();

    let mut workspace = WorkspaceDeps::new();
    for (_, table) in &manifests {
        let ws_deps = table
            .get("workspace")
            .and_then(|w| w.get("dependencies"))
            .and_then(|d| d.as_table());
        for (key, spec) in ws_deps.into_iter().flatten() {
            workspace.entry(key.clone()).or_insert_with(|| dep_package(key, spec));
        }
    }

    manifests
        .iter()
        .filter_map(|(manifest, table)| package(project, manifest, table, &workspace))
        .collect()
}

fn package(project: &Project, manifest: &Path, table: &toml::Table, workspace: &WorkspaceDeps) -> Option<Package> {
    let pkg = table.get("package")?.as_table()?;
    let name = pkg.get("name")?.as_str()?;
    let dir = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let auto = |key: &str| pkg.get(key).and_then(|v| v.as_bool()) != Some(false);

    let mut deps = Vec::new();
    collect_deps(table, workspace, &mut deps);
    if let Some(toml::Value::Table(targets)) = table.get("target") {
        for cfg in targets.values() {
            if let Some(t) = cfg.as_table() {
                collect_deps(t, workspace, &mut deps);
            }
        }
    }

    let lib = table.get("lib").and_then(|l| l.as_table());
    let lib_ident = ident(lib.and_then(|l| l.get("name")).and_then(|n| n.as_str()).unwrap_or(name));
    let mut targets: Vec<Target> = Vec::new();
    let mut push = |ident: String, rel: &Path, is_lib: bool| {
        let root = normalize(&dir.join(rel));
        if project.contains(&root) && !targets.iter().any(|t| t.root == root) {
            targets.push(Target { ident, root, is_lib });
        }
    };

    let lib_path = lib
        .and_then(|l| l.get("path"))
        .and_then(|p| p.as_str())
        .unwrap_or("src/lib.rs");
    push(lib_ident.clone(), Path::new(lib_path), true);

    // Explicit [[bin]], [[test]], [[example]], [[bench]] targets.
    for (section, default_dir) in [
        ("bin", "src/bin"),
        ("test", "tests"),
        ("example", "examples"),
        ("bench", "benches"),
    ] {
        let Some(toml::Value::Array(entries)) = table.get(section) else {
            continue;
        };
        for entry in entries {
            let target_name = entry.get("name").and_then(|n| n.as_str()).unwrap_or(name);
            let path = entry
                .get("path")
                .and_then(|p| p.as_str())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(format!("{default_dir}/{target_name}.rs")));
            push(ident(target_name), &path, false);
        }
    }
    if auto("autobins") {
        push(ident(name), Path::new("src/main.rs"), false);
    }

    // Auto-discovered targets: `<dir>/<name>.rs` and `<dir>/<name>/main.rs`.
    for (auto_key, auto_dir) in [
        ("autobins", "src/bin"),
        ("autotests", "tests"),
        ("autoexamples", "examples"),
        ("autobenches", "benches"),
    ] {
        if !auto(auto_key) {
            continue;
        }
        let base = normalize(&dir.join(auto_dir));
        for f in project.files() {
            let Ok(rest) = f.strip_prefix(&base) else { continue };
            let target = match rest.components().count() {
                1 if rest.extension().is_some_and(|e| e == "rs") => {
                    rest.file_stem().map(|s| s.to_string_lossy().into_owned())
                }
                2 if rest.file_name().is_some_and(|n| n == "main.rs") => {
                    rest.parent().map(|p| p.to_string_lossy().into_owned())
                }
                _ => None,
            };
            if let Some(t) = target {
                let rel = f.strip_prefix(&dir).unwrap_or(f);
                push(ident(&t), rel, false);
            }
        }
    }

    Some(Package {
        name: name.to_string(),
        lib_ident,
        deps,
        targets,
    })
}
