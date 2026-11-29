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
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use tangle_core::{FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Project, Resolution};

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
                    externs: HashMap::new(),
                });
                if target.is_lib {
                    lib_crate.insert(pkg.name.clone(), crate_idx);
                }
                let mut queue = VecDeque::from([(target.root.clone(), Vec::<String>::new(), true)]);
                while let Some((file, mod_path, is_mod_rs)) = queue.pop_front() {
                    let local = match by_path.get(&file) {
                        Some(l) => *l,
                        None => {
                            let source = project.read(&file)?;
                            let Parsed {
                                facts,
                                mods,
                                inline_mods,
                            } = parse::parse(&source);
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
                            by_path.insert(file.clone(), local);
                            local
                        }
                    };
                    let tree = &mut session.crates[crate_idx];
                    if tree.modules.values().any(|l| *l == local) && !mod_path.is_empty() {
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
                    for decl in mods.clone() {
                        if let Some(child) = child_file(project, &file, is_mod_rs, &decl) {
                            let mut p = mod_path.clone();
                            p.extend(decl.context.iter().cloned());
                            p.push(decl.name.clone());
                            let child_mod_rs =
                                decl.path_attr.is_some() || child.file_name().is_some_and(|n| n == "mod.rs");
                            queue.push_back((child, p, child_mod_rs));
                        }
                    }
                }
            }
        }

        // Wire extern crate names to internal library crates.
        for crate_idx in 0..session.crates.len() {
            let pkg = &packages[session.crates[crate_idx].package];
            let mut externs = HashMap::new();
            for (ident, dep_pkg) in &pkg.deps {
                if let Some(c) = lib_crate.get(dep_pkg) {
                    externs.insert(ident.clone(), *c);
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

    fn resolve_path(&self, crate_idx: usize, ctx: &[String], segs: &[String], speculative: bool) -> Resolution {
        let Some(first) = segs.first() else {
            return Resolution::Ignore;
        };
        let tree = &self.crates[crate_idx];
        let (tree_idx, base, rest): (usize, Vec<String>, &[String]) = match first.as_str() {
            "crate" => (crate_idx, Vec::new(), &segs[1..]),
            "self" => (crate_idx, ctx.to_vec(), &segs[1..]),
            "super" => {
                let n = segs.iter().take_while(|s| *s == "super").count();
                if n > ctx.len() {
                    return Resolution::Unresolved(format!("`{}` goes above the crate root", segs.join("::")));
                }
                (crate_idx, ctx[..ctx.len() - n].to_vec(), &segs[n..])
            }
            "$crate" | "Self" => return Resolution::Ignore,
            name => {
                let mut child = ctx.to_vec();
                child.push(name.to_string());
                if tree.modules.contains_key(&child) {
                    (crate_idx, ctx.to_vec(), segs)
                } else if let Some(c) = tree.externs.get(name) {
                    (*c, Vec::new(), &segs[1..])
                } else if speculative {
                    return Resolution::Ignore;
                } else {
                    return Resolution::External(name.to_string());
                }
            }
        };
        let target_tree = &self.crates[tree_idx];
        let mut path = base;
        let mut i = 0;
        while i < rest.len() {
            path.push(rest[i].clone());
            if target_tree.modules.contains_key(&path) {
                i += 1;
            } else {
                path.pop();
                break;
            }
        }
        match target_tree.modules.get(&path) {
            Some(module) => Resolution::Internal {
                module: *module,
                symbol: rest.get(i).cloned(),
            },
            None => Resolution::Unresolved(format!("module `{}` not found", path.join("::"))),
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
        for c in &decl.context {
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
        .map(|c| cargo::normalize(&c))
        .find(|c| project.contains(c))
}

impl LanguageSession for RustSession {
    fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    fn extract(&self, _project: &Project, module: LocalId) -> Result<FileFacts> {
        Ok(self.facts[module].clone())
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
