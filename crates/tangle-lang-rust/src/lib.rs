//! Rust language plugin for tangle.
//!
//! Modules are files reached through each crate's `mod` tree; inline `mod {}`
//! blocks fold into their file. `mod child;` is containment, not a dependency.
//! Edges come from `use` items and from `crate::`/`super::`/`self::`/extern-crate
//! paths in code. Every Rust edge is [`EdgeKind::Runtime`](tangle_core::EdgeKind).
//!
//! Known limitations: imports produced by macro expansion are invisible, and every
//! `#[cfg]`-gated module is included regardless of configuration.

mod cargo;
mod parse;

use anyhow::Result;
use parse::{ModDecl, Parsed};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tangle_core::{
    Binding, Conventions, FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Outside,
    Project, Resolution,
};

pub struct RustLanguage;

impl Language for RustLanguage {
    fn name(&self) -> &'static str {
        "rust"
    }

    fn detect(&self, project: &Project) -> bool {
        project
            .files()
            .iter()
            .any(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
    }

    fn discover(&self, project: &Project) -> Result<Box<dyn LanguageSession>> {
        Ok(Box::new(RustSession::discover(project)?))
    }
}

struct CrateTree {
    package: usize,
    /// Module path → file module.
    modules: HashMap<Vec<String>, LocalId>,
    /// File modules that belong to this crate.
    locals: HashSet<LocalId>,
    /// Declared modules (`mod x;`) whose file is missing or excluded.
    missing: HashSet<Vec<String>>,
    /// Extern crate identifier → crate index (internal crates only).
    externs: HashMap<String, usize>,
}

struct RustSession {
    modules: Vec<ModuleDecl>,
    facts: Vec<FileFacts>,
    /// (crate, module path) homes of each file module; the first one is used to resolve.
    homes: Vec<Vec<(usize, Vec<String>)>>,
    crates: Vec<CrateTree>,
}

/// Where a path points, before mapping to a module id.
enum Located {
    Module {
        krate: usize,
        path: Vec<String>,
        symbol: Option<String>,
    },
    Other(Resolution),
}

/// Bound on following `use` bindings while resolving one path (guards alias loops).
const MAX_BINDING_DEPTH: usize = 8;

impl RustSession {
    fn discover(project: &Project) -> Result<Self> {
        let packages = cargo::discover(project);
        let mut session = RustSession {
            modules: Vec::new(),
            facts: Vec::new(),
            homes: Vec::new(),
            crates: Vec::new(),
        };
        let mut by_path: HashMap<PathBuf, LocalId> = HashMap::new();
        let mut parsed_mods: Vec<(Vec<ModDecl>, Vec<Vec<String>>)> = Vec::new();
        let mut lib_crate: HashMap<String, usize> = HashMap::new();

        for (pkg_idx, pkg) in packages.iter().enumerate() {
            for target in &pkg.targets {
                let crate_idx = session.crates.len();
                session.crates.push(CrateTree {
                    package: pkg_idx,
                    modules: HashMap::new(),
                    locals: HashSet::new(),
                    missing: HashSet::new(),
                    externs: HashMap::new(),
                });
                if target.is_lib {
                    lib_crate.insert(pkg.name.clone(), crate_idx);
                }
                // Breadth-first over the mod tree, parsing each wave of new files in parallel.
                let mut frontier = vec![(target.root.clone(), Vec::<String>::new(), true)];
                while !frontier.is_empty() {
                    let mut fresh: Vec<(PathBuf, Vec<String>)> = Vec::new();
                    for (file, mod_path, _) in &frontier {
                        if !by_path.contains_key(file) && !fresh.iter().any(|(f, _)| f == file) {
                            fresh.push((file.clone(), mod_path.clone()));
                        }
                    }
                    let parsed: Vec<Result<Parsed>> = fresh
                        .par_iter()
                        .map(|(file, _)| Ok(parse::parse(&project.read(file)?)))
                        .collect();
                    for ((file, mod_path), parsed) in fresh.into_iter().zip(parsed) {
                        let Parsed {
                            facts,
                            mods,
                            inline_mods,
                        } = parsed?;
                        let local = session.modules.len();
                        let name = if mod_path.is_empty() {
                            target.ident.clone()
                        } else {
                            format!("{}::{}", target.ident, mod_path.join("::"))
                        };
                        session.modules.push(ModuleDecl {
                            path: file.clone(),
                            name,
                            package: Some(pkg.name.clone()),
                        });
                        session.facts.push(facts);
                        session.homes.push(Vec::new());
                        parsed_mods.push((mods, inline_mods));
                        by_path.insert(file, local);
                    }

                    let mut next = Vec::new();
                    for (file, mod_path, is_mod_rs) in frontier {
                        let local = by_path[&file];
                        let tree = &mut session.crates[crate_idx];
                        if !tree.locals.insert(local) {
                            continue; // already part of this crate (e.g. via #[path] loops)
                        }
                        tree.modules.insert(mod_path.clone(), local);
                        session.homes[local].push((crate_idx, mod_path.clone()));
                        let (mods, inline_mods) = &parsed_mods[local];
                        for inline in inline_mods {
                            let mut p = mod_path.clone();
                            p.extend(inline.iter().cloned());
                            tree.modules.entry(p).or_insert(local);
                        }
                        for decl in mods {
                            let mut p = mod_path.clone();
                            p.extend(decl.context.iter().cloned());
                            p.push(decl.name.clone());
                            match child_file(project, &file, is_mod_rs, decl) {
                                Some(child) => {
                                    let child_mod_rs =
                                        decl.path_attr.is_some() || child.file_name().is_some_and(|n| n == "mod.rs");
                                    next.push((child, p, child_mod_rs));
                                }
                                None => {
                                    tree.missing.insert(p);
                                }
                            }
                        }
                    }
                    frontier = next;
                }
            }
        }

        // Wire extern crate names to internal library crates. A renamed dependency is
        // referenced by its key; otherwise by the dependency's own `[lib] name`.
        let lib_ident: HashMap<&str, &str> = packages
            .iter()
            .map(|p| (p.name.as_str(), p.lib_ident.as_str()))
            .collect();
        for crate_idx in 0..session.crates.len() {
            let pkg = &packages[session.crates[crate_idx].package];
            let mut externs = HashMap::new();
            for dep in &pkg.deps {
                if let Some(c) = lib_crate.get(&dep.package) {
                    let name = if dep.renamed {
                        dep.key_ident.clone()
                    } else {
                        lib_ident
                            .get(dep.package.as_str())
                            .map_or(dep.key_ident.clone(), |s| s.to_string())
                    };
                    externs.insert(name, *c);
                }
            }
            if let Some(own_lib) = lib_crate.get(&pkg.name)
                && *own_lib != crate_idx
            {
                externs.insert(pkg.lib_ident.clone(), *own_lib);
            }
            session.crates[crate_idx].externs = externs;
        }
        Ok(session)
    }

    /// Find a module-level `use` binding named `name` in module `module_path` of `krate`,
    /// and locate what it points to.
    fn binding(&self, krate: usize, module_path: &[String], name: &str, depth: usize) -> Option<Located> {
        if depth >= MAX_BINDING_DEPTH {
            return None;
        }
        let file = *self.crates[krate].modules.get(module_path)?;
        let home = self.homes[file]
            .iter()
            .find(|(c, p)| *c == krate && module_path.starts_with(p))?;
        let inline_ctx = &module_path[home.1.len()..];
        let import = self.facts[file].imports.iter().find(|imp| {
            imp.binding == Some(Binding::Name(name.to_string()))
                && matches!(&imp.spec, ImportSpec::Path { context, .. } if context.as_slice() == inline_ctx)
        })?;
        let ImportSpec::Path { segments, .. } = &import.spec else {
            return None;
        };
        match self.locate(krate, module_path, segments, false, depth + 1) {
            located @ Located::Module { .. } => Some(located),
            Located::Other(_) => None,
        }
    }

    fn locate(&self, crate_idx: usize, ctx: &[String], segs: &[String], speculative: bool, depth: usize) -> Located {
        let Some(first) = segs.first() else {
            return Located::Other(Resolution::Ignore);
        };
        let tree = &self.crates[crate_idx];
        let (krate, base, rest): (usize, Vec<String>, &[String]) = match first.as_str() {
            "crate" => (crate_idx, Vec::new(), &segs[1..]),
            "self" => (crate_idx, ctx.to_vec(), &segs[1..]),
            "super" => {
                let n = segs.iter().take_while(|s| *s == "super").count();
                if n > ctx.len() {
                    return Located::Other(Resolution::Unresolved(format!(
                        "`{}` goes above the crate root",
                        segs.join("::")
                    )));
                }
                (crate_idx, ctx[..ctx.len() - n].to_vec(), &segs[n..])
            }
            "$crate" | "Self" => return Located::Other(Resolution::Ignore),
            name => {
                let mut child = ctx.to_vec();
                child.push(name.to_string());
                if tree.modules.contains_key(&child)
                    || tree.missing.contains(&child)
                    || self.binding(crate_idx, ctx, name, depth).is_some()
                {
                    (crate_idx, ctx.to_vec(), segs)
                } else if let Some(c) = tree.externs.get(name) {
                    (*c, Vec::new(), &segs[1..])
                } else if speculative {
                    return Located::Other(Resolution::Ignore);
                } else {
                    return Located::Other(Resolution::External(name.to_string()));
                }
            }
        };

        // Walk as deep as the segments name modules, following module aliases bound by `use`.
        let mut krate = krate;
        let mut path = base;
        let mut i = 0;
        while i < rest.len() {
            let target_tree = &self.crates[krate];
            let mut next = path.clone();
            next.push(rest[i].clone());
            if target_tree.modules.contains_key(&next) {
                path = next;
                i += 1;
                continue;
            }
            if target_tree.missing.contains(&next) {
                return Located::Other(Resolution::Unresolved(format!(
                    "module `{}` is declared but its file is missing or excluded",
                    next.join("::")
                )));
            }
            // Only module aliases are followed here; a binding to an item is left for the
            // core's re-export see-through, which records the `via` chain.
            match self.binding(krate, &path, &rest[i], depth) {
                Some(Located::Module {
                    krate: k,
                    path: p,
                    symbol: None,
                }) => {
                    krate = k;
                    path = p;
                    i += 1;
                }
                _ => break,
            }
        }
        if !self.crates[krate].modules.contains_key(&path) {
            return Located::Other(Resolution::Unresolved(format!(
                "module `{}` not found",
                path.join("::")
            )));
        }
        Located::Module {
            krate,
            path,
            symbol: rest.get(i).cloned(),
        }
    }

    fn resolve_path(&self, crate_idx: usize, ctx: &[String], segs: &[String], speculative: bool) -> Resolution {
        match self.locate(crate_idx, ctx, segs, speculative, 0) {
            Located::Module { krate, path, symbol } => Resolution::Internal {
                module: self.crates[krate].modules[&path],
                symbol,
            },
            Located::Other(resolution) => resolution,
        }
    }
}

/// Locate the file for an out-of-line `mod` declaration.
fn child_file(project: &Project, file: &Path, is_mod_rs: bool, decl: &ModDecl) -> Option<PathBuf> {
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let nested_base = || {
        let mut base = if is_mod_rs {
            dir.clone()
        } else {
            dir.join(file.file_stem().unwrap_or_default())
        };
        for c in &decl.dir {
            base.push(c);
        }
        base
    };
    let candidates = match &decl.path_attr {
        Some(p) if decl.context.is_empty() => vec![dir.join(p)],
        Some(p) => vec![nested_base().join(p)],
        None => {
            let base = nested_base();
            vec![
                base.join(format!("{}.rs", decl.name)),
                base.join(&decl.name).join("mod.rs"),
            ]
        }
    };
    candidates
        .into_iter()
        .map(|c| tangle_core::project::normalize(&c))
        .find(|c| project.contains(c))
}

impl LanguageSession for RustSession {
    fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    fn extract(&self, _project: &Project, module: LocalId) -> Result<FileFacts> {
        Ok(self.facts[module].clone())
    }

    /// Every module is in some target's `mod` tree, so cargo compiles it: a `.rs` file outside
    /// every tree is never a module at all.
    fn entries(&self, _project: &Project, _conventions: &Conventions) -> Outside {
        Outside {
            entries: (0..self.modules.len()).collect(),
            packages: Vec::new(),
        }
    }

    fn resolve(&self, from: LocalId, import: &Import) -> Resolution {
        let ImportSpec::Path { segments, context } = &import.spec else {
            return Resolution::Ignore;
        };
        let Some((crate_idx, mod_path)) = self.homes[from].first() else {
            return Resolution::Ignore;
        };
        let mut ctx = mod_path.clone();
        ctx.extend(context.iter().cloned());
        self.resolve_path(*crate_idx, &ctx, segments, !import.report_unresolved)
    }
}
