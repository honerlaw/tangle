//! The project's TypeScript modules and how a specifier resolves among them.

use crate::package::{self, package_name};
use crate::tsconfig::{Elision, Paths, Tsconfigs};
use crate::view::{View, Views, tsconfig_error};
use oxc_resolver::ResolveError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tangle_core::project::normalize;
use tangle_core::{LocalId, ModuleDecl, Project, Resolution};

/// File extensions analyzed as TypeScript/JavaScript modules.
pub const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Build-output directory names mapped back to source when an import lands in one that holds
/// no project files (it is ignored, excluded, or not built yet).
const BUILD_DIRS: &[&str] = &["dist", "build", "lib", "out", "esm", "cjs"];
/// Directory names nested inside build output (`dist/types/`, `dist/esm/`) that have no
/// counterpart under `src/`.
const BUILD_SUBDIRS: &[&str] = &[
    "dist", "build", "lib", "out", "esm", "cjs", "es", "module", "umd", "types", "typings",
];
/// Extensions stripped from a build-output file name to find its source stem.
const OUTPUT_EXTENSIONS: &[&str] = &[
    ".d.ts", ".d.mts", ".d.cts", ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".mts", ".cts",
];

/// The part of a path before its extension (`a/b.test.ts` → `a/b.test`).
fn without_extension(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains('/') => stem,
        _ => path,
    }
}

pub fn is_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
        && !path.components().any(|c| c.as_os_str() == "node_modules")
}

pub struct TsSession {
    pub root: PathBuf,
    pub modules: Vec<ModuleDecl>,
    /// Elision options from each module's nearest tsconfig.
    pub elision: Vec<Elision>,
    /// tsconfig `paths` per module, applied by tangle when oxc cannot load the tsconfig.
    pub paths: Vec<Option<Arc<Paths>>>,
    pub index: HashMap<PathBuf, LocalId>,
    /// How specifiers resolve: without suffixes first, then per `moduleSuffixes` list.
    pub views: Vec<View>,
    /// The view each module's nearest tsconfig asks for.
    pub module_views: Vec<usize>,
    /// The same per package directory that has such a module, for the files `package.json` names.
    pub package_views: HashMap<PathBuf, usize>,
    /// Workspace package name → its directory (relative to the root). When two packages
    /// share a name, the first directory in path order wins.
    pub workspace: BTreeMap<String, PathBuf>,
    /// Parsed `package.json` per workspace package directory.
    pub manifests: HashMap<PathBuf, serde_json::Value>,
    /// Every directory that contains a project file.
    pub dirs: HashSet<PathBuf>,
    /// tsconfig `(outDir, rootDir)` pairs: compiled output maps back to its source.
    pub layouts: Vec<(PathBuf, PathBuf)>,
}

pub fn is_bare(spec: &str) -> bool {
    !spec.starts_with('.') && !spec.starts_with('/') && !spec.starts_with('#')
}

/// The view each package's own files have, where a tsconfig gives them suffixes.
fn package_views(
    modules: &[ModuleDecl],
    views: &[usize],
    manifests: &BTreeMap<PathBuf, serde_json::Value>,
) -> HashMap<PathBuf, usize> {
    let mut out = HashMap::new();
    for (module, view) in modules.iter().zip(views).filter(|(_, view)| **view != 0) {
        let package = module.path.ancestors().skip(1).find(|d| manifests.contains_key(*d));
        out.entry(package.unwrap_or(Path::new("")).to_path_buf())
            .or_insert(*view);
    }
    out
}

impl TsSession {
    /// The source modules a subpath pattern (`./src/utils/*.ts`) in package `dir` matches: one
    /// `*` standing for any path, the extension ignored. A pattern into build output matches
    /// nothing here.
    pub fn pattern_entries(&self, dir: &Path, prefix: &str, suffix: &str) -> Vec<LocalId> {
        let prefix = normalize(&dir.join(prefix));
        let prefix = prefix.to_string_lossy();
        let suffix = without_extension(suffix);
        self.modules
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                let path = m.path.to_string_lossy().replace('\\', "/");
                let stem = without_extension(&path);
                stem.len() > prefix.len() + suffix.len() && stem.starts_with(&*prefix) && stem.ends_with(suffix)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn new(project: &Project) -> TsSession {
        let root = project.root().to_path_buf();
        let mut dirs = HashSet::new();
        for f in project.files() {
            for d in f.ancestors().skip(1) {
                if !dirs.insert(d.to_path_buf()) {
                    break;
                }
            }
        }
        let mut manifests: BTreeMap<PathBuf, serde_json::Value> = BTreeMap::new();
        for f in project.files() {
            if f.file_name().is_some_and(|n| n == "package.json")
                && !f.components().any(|c| c.as_os_str() == "node_modules")
            {
                let parsed = project
                    .read(f)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
                if let Some(v) = parsed {
                    manifests.insert(f.parent().map(Path::to_path_buf).unwrap_or_default(), v);
                }
            }
        }
        let mut workspace = BTreeMap::new();
        for (dir, manifest) in &manifests {
            if let Some(name) = manifest.get("name").and_then(|n| n.as_str()) {
                workspace.entry(name.to_string()).or_insert_with(|| dir.clone());
            }
        }

        let mut tsconfigs = Tsconfigs::new(project, &workspace);
        let mut views = Views::new();
        let mut module_views = Vec::new();
        let mut modules = Vec::new();
        let mut elision = Vec::new();
        let mut paths = Vec::new();
        let mut index = HashMap::new();
        for f in project.files().iter().filter(|f| is_source(f)) {
            let package = f
                .ancestors()
                .skip(1)
                .find_map(|d| manifests.get(d))
                .and_then(|m| m.get("name").and_then(|n| n.as_str()).map(str::to_string));
            index.insert(f.clone(), modules.len());
            elision.push(tsconfigs.for_dir(f.parent().unwrap_or(Path::new(""))));
            paths.push(tsconfigs.paths_for_dir(f.parent().unwrap_or(Path::new(""))));
            module_views.push(views.of(tsconfigs.suffixes_for(f).as_deref(), project));
            modules.push(ModuleDecl {
                path: f.clone(),
                name: f.with_extension("").to_string_lossy().replace('\\', "/"),
                package,
            });
        }

        let package_views = package_views(&modules, &module_views, &manifests);
        let layouts = tsconfigs.output_layouts();
        let manifests = manifests.into_iter().collect();
        TsSession {
            root,
            modules,
            elision,
            paths,
            index,
            views: views.into_list(),
            module_views,
            package_views,
            workspace,
            manifests,
            dirs,
            layouts,
        }
    }

    /// Map a build-output file (`packages/x/dist/types/a.d.ts`) back to its source
    /// (`packages/x/src/a.ts`). Applies only when the build directory holds no project files,
    /// so a real source directory named `lib/` is never rewritten.
    pub fn source_for(&self, view: &View, rel: &Path) -> Option<LocalId> {
        // A tsconfig that compiles `rootDir` into `outDir` says exactly where the source is.
        for (out_dir, root_dir) in &self.layouts {
            if let Ok(rest) = rel.strip_prefix(out_dir)
                && !self.dirs.contains(out_dir)
                && let Some(id) = self.source_file(view, &root_dir.join(rest))
            {
                return Some(id);
            }
        }
        let comps: Vec<&OsStr> = rel.components().map(|c| c.as_os_str()).collect();
        for i in 0..comps.len().saturating_sub(1) {
            if !comps[i].to_str().is_some_and(|n| BUILD_DIRS.contains(&n)) {
                continue;
            }
            let build_dir: PathBuf = comps[..=i].iter().collect();
            if self.dirs.contains(&build_dir) {
                continue;
            }
            let mut j = i + 1;
            while j + 1 < comps.len() && comps[j].to_str().is_some_and(|n| BUILD_SUBDIRS.contains(&n)) {
                j += 1;
            }
            let parent: PathBuf = comps[..i].iter().collect();
            let rest: PathBuf = comps[j..].iter().collect();
            for base in [parent.join("src"), parent.clone()] {
                if let Some(id) = self.source_file(view, &base.join(&rest)) {
                    return Some(id);
                }
            }
        }
        None
    }

    /// The source module for an output file name (`a.d.ts`, `a.js` → `a.ts`, `a.tsx`, ...).
    fn source_file(&self, view: &View, p: &Path) -> Option<LocalId> {
        let file = p.file_name()?.to_str()?;
        let stem = OUTPUT_EXTENSIONS
            .iter()
            .find_map(|e| file.strip_suffix(e))
            .unwrap_or(file);
        EXTENSIONS.iter().find_map(|ext| {
            view.tried
                .iter()
                .find_map(|s| self.index.get(&p.with_file_name(format!("{stem}{s}.{ext}"))).copied())
        })
    }

    /// Resolve from module `from` with its tsconfig. When oxc cannot load that tsconfig (an
    /// `extends` of a package that is not installed, e.g. `expo/tsconfig.base`), resolve without
    /// it, applying the tsconfig's `paths` as read by tangle.
    pub fn resolve_from(
        &self,
        view: &View,
        from: LocalId,
        spec: &str,
    ) -> Result<oxc_resolver::Resolution, ResolveError> {
        let file = self.root.join(&self.modules[from].path);
        match view.resolver.resolve_file(&file, spec) {
            Err(e) if tsconfig_error(&e) => {
                let alias = || {
                    self.paths[from].iter().flat_map(|p| p.candidates(spec)).find_map(|c| {
                        let abs = self.root.join(c);
                        let (dir, name) = (abs.parent()?, abs.file_name()?.to_str()?);
                        view.plain.resolve(dir, &format!("./{name}")).ok()
                    })
                };
                match is_bare(spec).then(alias).flatten() {
                    Some(r) => Ok(r),
                    None => view.plain.resolve_file(&file, spec),
                }
            }
            other => other,
        }
    }

    /// Classify a resolved path (absolute, or relative to the root).
    pub fn classify(&self, view: &View, path: &Path, spec: &str, symbol: Option<String>) -> Resolution {
        let rel = if path.is_absolute() {
            match path.strip_prefix(&self.root) {
                Ok(r) => r,
                // Outside the project: a package, or a symlinked file resolved to its real path.
                Err(_) if is_bare(spec) => return Resolution::External(package_name(spec).to_string()),
                Err(_) => return Resolution::Ignore,
            }
        } else {
            path
        };
        if let Some(id) = self.index.get(rel) {
            return Resolution::Internal { module: *id, symbol };
        }
        if rel.components().any(|c| c.as_os_str() == "node_modules") {
            return if is_bare(spec) {
                Resolution::External(package_name(spec).to_string())
            } else {
                Resolution::Ignore
            };
        }
        if let Some(id) = self.source_for(view, rel) {
            return Resolution::Internal { module: id, symbol };
        }
        if is_bare(spec) && self.workspace.contains_key(package_name(spec)) {
            return Resolution::Unresolved(format!(
                "`{spec}` resolves to `{}`, which has no matching source file",
                rel.display()
            ));
        }
        // An asset (`./theme.css`, `@/logo.png`), or a file that is excluded from analysis.
        Resolution::Ignore
    }

    /// Resolve a workspace package specifier without `node_modules`.
    pub fn workspace_resolve(&self, view: &View, spec: &str, symbol: Option<String>) -> Resolution {
        let name = package_name(spec);
        let Some(dir) = self.workspace.get(name) else {
            return Resolution::External(name.to_string());
        };
        let abs_dir = self.root.join(dir);
        let sub = spec[name.len()..].trim_start_matches('/');
        let internal = |r: Resolution| matches!(r, Resolution::Internal { .. });

        // A self-reference from inside the package applies its `exports` to existing files.
        if let Ok(r) = view.resolve_file(&abs_dir.join("package.json"), spec) {
            let res = self.classify(view, r.path(), spec, symbol.clone());
            if internal(res.clone()) {
                return res;
            }
        }
        // Entry points named by package.json, which may be unbuilt output (`dist/index.js`).
        if let Some(manifest) = self.manifests.get(dir) {
            for target in package::entry_targets(manifest, sub) {
                let rel = normalize(&dir.join(&target));
                let res = self.classify(view, &rel, spec, symbol.clone());
                if internal(res.clone()) {
                    return res;
                }
                if let Ok(r) = view
                    .resolver
                    .resolve(&abs_dir, &format!("./{}", target.trim_start_matches("./")))
                {
                    let res = self.classify(view, r.path(), spec, symbol.clone());
                    if internal(res.clone()) {
                        return res;
                    }
                }
            }
        }
        // The package directory itself, then the conventional `src/` entry.
        let plain = if sub.is_empty() {
            ".".to_string()
        } else {
            format!("./{sub}")
        };
        let src = if sub.is_empty() {
            "./src/index".to_string()
        } else {
            format!("./src/{sub}")
        };
        for candidate in [plain, src] {
            if let Ok(r) = view.resolver.resolve(&abs_dir, &candidate) {
                let res = self.classify(view, r.path(), spec, symbol.clone());
                if internal(res.clone()) {
                    return res;
                }
            }
        }
        Resolution::Unresolved(format!("cannot resolve `{spec}` in workspace package `{name}`"))
    }
}
