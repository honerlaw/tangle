//! TypeScript / JavaScript language plugin for tangle.
//!
//! Files are parsed with tree-sitter-typescript (TSX grammar for `.tsx` and JavaScript) and
//! imports are resolved with `oxc_resolver`, which applies the nearest `tsconfig.json`
//! (`paths`, `baseUrl`, project references), `package.json` `exports`/`main`, index files and
//! extension aliases (`./a.js` → `a.ts`). Workspace packages resolve even when `node_modules`
//! is not installed (as in most CI checkouts), and imports of a package's build output map
//! back to its source files, so the graph is the same whether or not the repo was built.

mod extract;
mod lookup;
mod outside;
mod package;
mod projects;
mod session;
mod tool_config;
mod tsconfig;
mod variants;
mod view;

use anyhow::Result;
use extract::Dialect;
use oxc_resolver::ResolveError;
use session::{TsSession, is_bare, is_source};
use std::path::Path;
use tangle_core::project::normalize;
use tangle_core::{
    Conventions, FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Outside, Project,
    Resolution,
};
use view::View;

pub struct TypeScriptLanguage;

/// A declaration file (`.d.ts`, `.d.mts`, `.d.cts`): the compiler loads it through `include`.
fn is_declaration(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| [".d.ts", ".d.mts", ".d.cts"].iter().any(|e| n.ends_with(e)))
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
    fn entries(&self, project: &Project, conventions: &Conventions) -> Outside {
        let mut used = outside::used(self, project, conventions);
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
                let view = self.package_view(dir);
                let found = self.widen(view, None, self.package_target(view, dir, target), || {
                    self.package_target(self.base(), dir, target)
                });
                out.extend(found.modules());
            }
        }
        used.entries.append(&mut out);
        used
    }

    fn resolve(&self, from: LocalId, import: &Import) -> Resolution {
        let ImportSpec::Specifier { specifier, names } = &import.spec else {
            return Resolution::Ignore;
        };
        // Bundler query suffixes (`./icon.svg?raw`) are not part of the path.
        let spec = specifier.split('?').next().unwrap_or(specifier);
        let find = |view: &View| self.find(view, from, spec, names.first().cloned());
        let view = self.view(from);
        self.widen(view, Some(from), find(view), || find(self.base()))
    }
}

impl TsSession {
    /// The one file `spec`, imported by `from`, resolves to first.
    fn find(&self, view: &View, from: LocalId, spec: &str, symbol: Option<String>) -> Resolution {
        match self.resolve_from(view, from, spec) {
            Ok(r) => self.classify(view, r.path(), spec, symbol),
            Err(ResolveError::Builtin { .. }) => Resolution::External(spec.trim_start_matches("node:").to_string()),
            Err(_) if is_bare(spec) => match self.framework_alias(&self.modules[from].path, spec) {
                Some(module) => Resolution::Internal { module, symbol },
                None => self.workspace_resolve(view, spec, symbol),
            },
            // A build-output path that is absent from a checkout (`../dist/x.js`) still names a source file.
            Err(_) => {
                let dir = self.modules[from].path.parent().unwrap_or(Path::new(""));
                match self.source_for(view, &normalize(&dir.join(spec))) {
                    Some(id) => Resolution::Internal { module: id, symbol },
                    None => Resolution::Unresolved(format!("cannot resolve `{spec}`")),
                }
            }
        }
    }

    /// The file `target`, named by the `package.json` in `dir`, resolves to first.
    fn package_target(&self, view: &View, dir: &Path, target: &str) -> Resolution {
        let listed = self.classify(view, &normalize(&dir.join(target)), "./entry", None);
        if matches!(listed, Resolution::Internal { .. }) {
            return listed;
        }
        match view.resolver.resolve(self.root.join(dir), &format!("./{target}")) {
            Ok(r) => self.classify(view, r.path(), "./entry", None),
            Err(_) => listed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::package::package_name;

    #[test]
    fn package_names() {
        assert_eq!(package_name("react"), "react");
        assert_eq!(package_name("react-dom/client"), "react-dom");
        assert_eq!(package_name("@scope/pkg"), "@scope/pkg");
        assert_eq!(package_name("@scope/pkg/sub/path"), "@scope/pkg");
    }
}
