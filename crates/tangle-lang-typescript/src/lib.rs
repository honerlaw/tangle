//! TypeScript / JavaScript language plugin for tangle.
//!
//! Files are parsed with tree-sitter-typescript (TSX grammar for `.tsx` and JavaScript) and
//! imports are resolved with `oxc_resolver`, which applies the nearest `tsconfig.json`
//! (`paths`, `baseUrl`, project references), `package.json` `exports`/`main`, index files and
//! extension aliases (`./a.js` → `a.ts`). Workspace packages resolve even when `node_modules`
//! is not installed (as in most CI checkouts).

mod extract;

use anyhow::Result;
use extract::Dialect;
use oxc_resolver::{ResolveError, ResolveOptions, Resolver, TsconfigDiscovery};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use tangle_core::{FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Project, Resolution};

/// File extensions analyzed as TypeScript/JavaScript modules.
pub const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Build-output directory names mapped back to `src` when an import resolves into one.
const BUILD_DIRS: &[&str] = &["dist", "build", "lib", "out", "esm", "cjs"];

pub struct TypeScriptLanguage;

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
    index: HashMap<PathBuf, LocalId>,
    resolver: Resolver,
    /// Workspace package name → its directory (relative to the root).
    workspace: HashMap<String, PathBuf>,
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

/// Normalize `a/./b/../c` to `a/c` without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn is_bare(spec: &str) -> bool {
    !spec.starts_with('.') && !spec.starts_with('/') && !spec.starts_with('#')
}

impl TsSession {
    fn new(project: &Project) -> TsSession {
        let root = project.root().to_path_buf();
        // package.json name per directory.
        let mut packages: HashMap<PathBuf, String> = HashMap::new();
        for f in project.files() {
            if f.file_name().is_some_and(|n| n == "package.json")
                && !f.components().any(|c| c.as_os_str() == "node_modules")
            {
                let name = project
                    .read(f)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string));
                if let Some(name) = name {
                    packages.insert(f.parent().map(Path::to_path_buf).unwrap_or_default(), name);
                }
            }
        }
        let workspace = packages.iter().map(|(dir, name)| (name.clone(), dir.clone())).collect();

        let mut modules = Vec::new();
        let mut index = HashMap::new();
        for f in project.files().iter().filter(|f| is_source(f)) {
            let package = f.ancestors().skip(1).find_map(|d| packages.get(d)).cloned();
            index.insert(f.clone(), modules.len());
            modules.push(ModuleDecl {
                path: f.clone(),
                name: f.with_extension("").to_string_lossy().replace('\\', "/"),
                package,
            });
        }

        let ext = |e: &[&str]| e.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let resolver = Resolver::new(ResolveOptions {
            tsconfig: Some(TsconfigDiscovery::Auto),
            extensions: ext(&[
                ".ts", ".tsx", ".d.ts", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json",
            ]),
            extension_alias: vec![
                (".js".into(), ext(&[".ts", ".tsx", ".d.ts", ".js", ".jsx"])),
                (".jsx".into(), ext(&[".tsx", ".jsx"])),
                (".mjs".into(), ext(&[".mts", ".d.mts", ".mjs"])),
                (".cjs".into(), ext(&[".cts", ".d.cts", ".cjs"])),
            ],
            condition_names: ext(&["types", "import", "require", "node", "default"]),
            main_fields: ext(&["types", "typings", "module", "main"]),
            builtin_modules: true,
            ..ResolveOptions::default()
        });
        TsSession {
            root,
            modules,
            index,
            resolver,
            workspace,
        }
    }

    /// Resolve a workspace package specifier without `node_modules`: through the package's own
    /// `exports` (a self-reference from inside it), else its directory and `main`.
    fn workspace_resolve(&self, spec: &str) -> Option<PathBuf> {
        let name = package_name(spec);
        let dir = self.root.join(self.workspace.get(name)?);
        if let Ok(r) = self.resolver.resolve_file(dir.join("package.json"), spec) {
            return Some(r.path().to_path_buf());
        }
        let sub = spec[name.len()..].trim_start_matches('/');
        let rel = if sub.is_empty() {
            ".".to_string()
        } else {
            format!("./{sub}")
        };
        self.resolver.resolve(&dir, &rel).ok().map(|r| r.path().to_path_buf())
    }

    /// Map a build-output file (`packages/x/dist/a.d.ts`) back to its source (`packages/x/src/a.ts`).
    fn source_for(&self, rel: &Path) -> Option<LocalId> {
        let comps: Vec<Component<'_>> = rel.components().collect();
        for (i, c) in comps.iter().enumerate() {
            let Some(name) = c.as_os_str().to_str() else { continue };
            if !BUILD_DIRS.contains(&name) {
                continue;
            }
            for replacement in [Some("src"), None] {
                let mut p = PathBuf::new();
                for (j, part) in comps.iter().enumerate() {
                    if j == i {
                        if let Some(r) = replacement {
                            p.push(r);
                        }
                    } else {
                        p.push(part.as_os_str());
                    }
                }
                let file = p.file_name()?.to_str()?.to_string();
                let stem = [
                    ".d.ts", ".d.mts", ".d.cts", ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx",
                ]
                .iter()
                .find_map(|e| file.strip_suffix(e))
                .unwrap_or(&file)
                .to_string();
                for ext in EXTENSIONS {
                    if let Some(id) = self.index.get(&p.with_file_name(format!("{stem}.{ext}"))) {
                        return Some(*id);
                    }
                }
            }
        }
        None
    }

    fn classify(&self, abs: &Path, spec: &str, symbol: Option<String>) -> Resolution {
        let Ok(rel) = abs.strip_prefix(&self.root) else {
            return Resolution::External(package_name(spec).to_string());
        };
        if let Some(id) = self.index.get(rel) {
            return Resolution::Internal { module: *id, symbol };
        }
        if rel.components().any(|c| c.as_os_str() == "node_modules") {
            return Resolution::External(package_name(spec).to_string());
        }
        if let Some(id) = self.source_for(rel) {
            return Resolution::Internal { module: id, symbol };
        }
        if is_bare(spec) && !self.workspace.contains_key(package_name(spec)) {
            return Resolution::External(package_name(spec).to_string());
        }
        // An asset (`.css`, `.json`), or a file that is excluded or not part of the project.
        Resolution::Ignore
    }
}

impl LanguageSession for TsSession {
    fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    fn extract(&self, project: &Project, module: LocalId) -> Result<FileFacts> {
        let path = &self.modules[module].path;
        let source = project.read(path)?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("ts");
        Ok(extract::extract(&source, Dialect::for_extension(ext)))
    }

    fn resolve(&self, from: LocalId, import: &Import) -> Resolution {
        let ImportSpec::Specifier { specifier, names } = &import.spec else {
            return Resolution::Ignore;
        };
        let symbol = names.first().cloned();
        // Bundler query suffixes (`./icon.svg?raw`) are not part of the path.
        let spec = specifier.split('?').next().unwrap_or(specifier);
        let file = self.root.join(&self.modules[from].path);
        match self.resolver.resolve_file(&file, spec) {
            Ok(r) => self.classify(r.path(), spec, symbol),
            Err(ResolveError::Builtin { .. }) => Resolution::External(spec.trim_start_matches("node:").to_string()),
            Err(_) if is_bare(spec) => match self.workspace_resolve(spec) {
                Some(path) => self.classify(&path, spec, symbol),
                None if self.workspace.contains_key(package_name(spec)) => Resolution::Unresolved(format!(
                    "cannot resolve `{spec}` in workspace package `{}`",
                    package_name(spec)
                )),
                None => Resolution::External(package_name(spec).to_string()),
            },
            // A build-output path that is absent from a checkout (`../dist/x.js`) still names a source file.
            Err(_) => {
                let target = normalize(&self.modules[from].path.parent().unwrap_or(Path::new("")).join(spec));
                match self.source_for(&target) {
                    Some(id) => Resolution::Internal { module: id, symbol },
                    None => Resolution::Unresolved(format!("cannot resolve `{spec}`")),
                }
            }
        }
    }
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
