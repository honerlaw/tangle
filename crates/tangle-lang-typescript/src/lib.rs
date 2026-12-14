//! TypeScript / JavaScript language plugin for tangle.
//!
//! Files are parsed with tree-sitter-typescript (TSX grammar for `.tsx` and JavaScript) and
//! imports are resolved with `oxc_resolver`, which applies the nearest `tsconfig.json`
//! (`paths`, `baseUrl`, project references), `package.json` `exports`/`main`, index files and
//! extension aliases (`./a.js` → `a.ts`). Workspace packages resolve even when `node_modules`
//! is not installed (as in most CI checkouts), and imports of a package's build output map
//! back to its source files, so the graph is the same whether or not the repo was built.

mod extract;
mod package;
mod tsconfig;

use anyhow::Result;
use extract::Dialect;
use oxc_resolver::{ResolveError, ResolveOptions, Resolver, TsconfigDiscovery};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tangle_core::{FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Project, Resolution};
use tsconfig::{Elision, Paths, Tsconfigs, normalize};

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

pub struct TypeScriptLanguage;

/// The part of a path before its extension (`a/b.test.ts` → `a/b.test`).
fn without_extension(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains('/') => stem,
        _ => path,
    }
}

/// A declaration file (`.d.ts`, `.d.mts`, `.d.cts`): the compiler loads it through `include`.
fn is_declaration(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| [".d.ts", ".d.mts", ".d.cts"].iter().any(|e| n.ends_with(e)))
}

fn is_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e))
        && !path.components().any(|c| c.as_os_str() == "node_modules")
}

impl Language for TypeScriptLanguage {
    fn name(&self) -> &'static str {
        "typescript"
    }

    fn detect(&self, project: &Project) -> bool {
        project.files().iter().any(|f| is_source(f))
    }

    fn discover(&self, project: &Project) -> Result<Box<dyn LanguageSession>> {
        Ok(Box::new(TsSession::new(project)))
    }
}

struct TsSession {
    root: PathBuf,
    modules: Vec<ModuleDecl>,
    /// Elision options from each module's nearest tsconfig.
    elision: Vec<Elision>,
    /// tsconfig `paths` per module, applied by tangle when oxc cannot load the tsconfig.
    paths: Vec<Option<Arc<Paths>>>,
    index: HashMap<PathBuf, LocalId>,
    resolver: Resolver,
    /// The same resolver without tsconfig discovery, for files whose tsconfig cannot be loaded
    /// (an `extends` of a package that is not installed, e.g. `expo/tsconfig.base`).
    plain: Resolver,
    /// Workspace package name → its directory (relative to the root). When two packages
    /// share a name, the first directory in path order wins.
    workspace: BTreeMap<String, PathBuf>,
    /// Parsed `package.json` per workspace package directory.
    manifests: HashMap<PathBuf, serde_json::Value>,
    /// Every directory that contains a project file.
    dirs: HashSet<PathBuf>,
    /// tsconfig `(outDir, rootDir)` pairs: compiled output maps back to its source.
    layouts: Vec<(PathBuf, PathBuf)>,
}

fn package_name(spec: &str) -> &str {
    let mut parts = spec.splitn(3, '/');
    let first = parts.next().unwrap_or(spec);
    if first.starts_with('@')
        && let Some(second) = parts.next()
    {
        return &spec[..first.len() + 1 + second.len()];
    }
    first
}

fn is_bare(spec: &str) -> bool {
    !spec.starts_with('.') && !spec.starts_with('/') && !spec.starts_with('#')
}

impl TsSession {
    /// The source modules a subpath pattern (`./src/utils/*.ts`) in package `dir` matches: one
    /// `*` standing for any path, the extension ignored. A pattern into build output matches
    /// nothing here.
    fn pattern_entries(&self, dir: &Path, prefix: &str, suffix: &str) -> Vec<LocalId> {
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

    fn new(project: &Project) -> TsSession {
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

        let mut tsconfigs = Tsconfigs::new(project);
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
            modules.push(ModuleDecl {
                path: f.clone(),
                name: f.with_extension("").to_string_lossy().replace('\\', "/"),
                package,
            });
        }

        let layouts = tsconfigs.output_layouts();
        let ext = |e: &[&str]| e.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Runtime files before declarations: `./a` with `a.js` and `a.d.ts` is the JavaScript.
        let options = ResolveOptions {
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: ext(&[
                ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".d.ts", ".d.mts", ".d.cts", ".json",
            ]),
            extension_alias: vec![
                (".js".into(), ext(&[".ts", ".tsx", ".js", ".jsx", ".d.ts"])),
                (".jsx".into(), ext(&[".tsx", ".jsx"])),
                (".mjs".into(), ext(&[".mts", ".mjs", ".d.mts"])),
                (".cjs".into(), ext(&[".cts", ".cjs", ".d.cts"])),
            ],
            // Runtime conditions only; a `types`-only entry is read from package.json by the
            // workspace fallback.
            condition_names: ext(&["import", "require", "node", "default"]),
            main_fields: ext(&["module", "main"]),
            builtin_modules: true,
            ..ResolveOptions::default()
        };
        let plain = Resolver::new(ResolveOptions {
            tsconfig: None,
            ..options.clone()
        });
        let resolver = Resolver::new(options);
        let manifests = manifests.into_iter().collect();
        TsSession {
            root,
            modules,
            elision,
            paths,
            index,
            resolver,
            plain,
            workspace,
            manifests,
            dirs,
            layouts,
        }
    }

    /// Map a build-output file (`packages/x/dist/types/a.d.ts`) back to its source
    /// (`packages/x/src/a.ts`). Applies only when the build directory holds no project files,
    /// so a real source directory named `lib/` is never rewritten.
    fn source_for(&self, rel: &Path) -> Option<LocalId> {
        // A tsconfig that compiles `rootDir` into `outDir` says exactly where the source is.
        for (out_dir, root_dir) in &self.layouts {
            if let Ok(rest) = rel.strip_prefix(out_dir)
                && !self.dirs.contains(out_dir)
                && let Some(id) = self.source_file(&root_dir.join(rest))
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
                if let Some(id) = self.source_file(&base.join(&rest)) {
                    return Some(id);
                }
            }
        }
        None
    }

    /// The source module for an output file name (`a.d.ts`, `a.js` → `a.ts`, `a.tsx`, ...).
    fn source_file(&self, p: &Path) -> Option<LocalId> {
        let file = p.file_name()?.to_str()?;
        let stem = OUTPUT_EXTENSIONS
            .iter()
            .find_map(|e| file.strip_suffix(e))
            .unwrap_or(file);
        EXTENSIONS
            .iter()
            .find_map(|ext| self.index.get(&p.with_file_name(format!("{stem}.{ext}"))).copied())
    }

    /// Resolve from module `from` with its tsconfig. When oxc cannot load that tsconfig (an
    /// `extends` of a package that is not installed, e.g. `expo/tsconfig.base`), resolve without
    /// it, applying the tsconfig's `paths` as read by tangle.
    fn resolve_from(&self, from: LocalId, spec: &str) -> Result<oxc_resolver::Resolution, ResolveError> {
        let file = self.root.join(&self.modules[from].path);
        match self.resolver.resolve_file(&file, spec) {
            Err(e) if tsconfig_error(&e) => {
                let alias = || {
                    self.paths[from].iter().flat_map(|p| p.candidates(spec)).find_map(|c| {
                        let abs = self.root.join(c);
                        let (dir, name) = (abs.parent()?, abs.file_name()?.to_str()?);
                        self.plain.resolve(dir, &format!("./{name}")).ok()
                    })
                };
                match is_bare(spec).then(alias).flatten() {
                    Some(r) => Ok(r),
                    None => self.plain.resolve_file(&file, spec),
                }
            }
            other => other,
        }
    }

    /// `resolve_file`, retried without tsconfig discovery when the tsconfig cannot be loaded.
    fn resolve_file(&self, file: &Path, spec: &str) -> Result<oxc_resolver::Resolution, ResolveError> {
        match self.resolver.resolve_file(file, spec) {
            Err(e) if tsconfig_error(&e) => self.plain.resolve_file(file, spec),
            other => other,
        }
    }

    /// Classify a resolved path (absolute, or relative to the root).
    fn classify(&self, path: &Path, spec: &str, symbol: Option<String>) -> Resolution {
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
        if let Some(id) = self.source_for(rel) {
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
    fn workspace_resolve(&self, spec: &str, symbol: Option<String>) -> Resolution {
        let name = package_name(spec);
        let Some(dir) = self.workspace.get(name) else {
            return Resolution::External(name.to_string());
        };
        let abs_dir = self.root.join(dir);
        let sub = spec[name.len()..].trim_start_matches('/');
        let internal = |r: Resolution| matches!(r, Resolution::Internal { .. });

        // A self-reference from inside the package applies its `exports` to existing files.
        if let Ok(r) = self.resolve_file(&abs_dir.join("package.json"), spec) {
            let res = self.classify(r.path(), spec, symbol.clone());
            if internal(res.clone()) {
                return res;
            }
        }
        // Entry points named by package.json, which may be unbuilt output (`dist/index.js`).
        if let Some(manifest) = self.manifests.get(dir) {
            for target in package::entry_targets(manifest, sub) {
                let rel = normalize(&dir.join(&target));
                let res = self.classify(&rel, spec, symbol.clone());
                if internal(res.clone()) {
                    return res;
                }
                if let Ok(r) = self
                    .resolver
                    .resolve(&abs_dir, &format!("./{}", target.trim_start_matches("./")))
                {
                    let res = self.classify(r.path(), spec, symbol.clone());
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
            if let Ok(r) = self.resolver.resolve(&abs_dir, &candidate) {
                let res = self.classify(r.path(), spec, symbol.clone());
                if internal(res.clone()) {
                    return res;
                }
            }
        }
        Resolution::Unresolved(format!("cannot resolve `{spec}` in workspace package `{name}`"))
    }
}

impl LanguageSession for TsSession {
    fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    fn extract(&self, project: &Project, module: LocalId) -> Result<FileFacts> {
        let path = &self.modules[module].path;
        let source = project.read(path)?;
        Ok(extract::extract(&source, Dialect::for_path(path, self.elision[module])))
    }

    /// Each package's entry points (`exports`, `main`, `module`, `types`, `bin`, mapped back from
    /// build output to source) and the project files its `scripts` name; declaration files,
    /// which the compiler loads without an import.
    fn entries(&self, _project: &Project) -> Vec<LocalId> {
        let mut out: Vec<LocalId> = self
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| is_declaration(&m.path))
            .map(|(i, _)| i)
            .collect();
        for (dir, manifest) in &self.manifests {
            for target in package::all_targets(manifest) {
                let target = target.trim_start_matches("./");
                if let Some((prefix, suffix)) = target.split_once('*') {
                    out.extend(self.pattern_entries(dir, prefix, suffix));
                    continue;
                }
                let rel = normalize(&dir.join(target));
                if let Resolution::Internal { module, .. } = self.classify(&rel, "./entry", None) {
                    out.push(module);
                } else if let Ok(r) = self.resolver.resolve(self.root.join(dir), &format!("./{target}"))
                    && let Resolution::Internal { module, .. } = self.classify(r.path(), "./entry", None)
                {
                    out.push(module);
                }
            }
        }
        out
    }

    fn resolve(&self, from: LocalId, import: &Import) -> Resolution {
        let ImportSpec::Specifier { specifier, names } = &import.spec else {
            return Resolution::Ignore;
        };
        let symbol = names.first().cloned();
        // Bundler query suffixes (`./icon.svg?raw`) are not part of the path.
        let spec = specifier.split('?').next().unwrap_or(specifier);
        match self.resolve_from(from, spec) {
            Ok(r) => self.classify(r.path(), spec, symbol),
            Err(ResolveError::Builtin { .. }) => Resolution::External(spec.trim_start_matches("node:").to_string()),
            Err(_) if is_bare(spec) => self.workspace_resolve(spec, symbol),
            // A build-output path that is absent from a checkout (`../dist/x.js`) still names a source file.
            Err(_) => {
                let dir = self.modules[from].path.parent().unwrap_or(Path::new(""));
                match self.source_for(&normalize(&dir.join(spec))) {
                    Some(id) => Resolution::Internal { module: id, symbol },
                    None => Resolution::Unresolved(format!("cannot resolve `{spec}`")),
                }
            }
        }
    }
}

/// The resolver could not load the file's tsconfig (not: the import is missing).
fn tsconfig_error(e: &ResolveError) -> bool {
    matches!(
        e,
        ResolveError::TsconfigNotFound(_)
            | ResolveError::TsconfigCircularExtend(_)
            | ResolveError::TsconfigSelfReference(_)
            | ResolveError::Json(_)
            // `extends` of an installed package that does not export that file.
            | ResolveError::PackagePathNotExported { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::package_name;

    #[test]
    fn package_names() {
        assert_eq!(package_name("react"), "react");
        assert_eq!(package_name("react-dom/client"), "react-dom");
        assert_eq!(package_name("@scope/pkg"), "@scope/pkg");
        assert_eq!(package_name("@scope/pkg/sub/path"), "@scope/pkg");
    }
}
