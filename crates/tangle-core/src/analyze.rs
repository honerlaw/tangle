//! Builds the dependency graph from language plugins, including re-export see-through.

use crate::language::{Binding, FileFacts, Import, ImportSpec, Language, LanguageSession, Resolution};
use crate::model::{Diagnostic, Edge, EdgeKind, ExternalImport, Graph, Module, ModuleId, Site, WHOLE_MODULE};
use crate::project::Project;
use anyhow::Result;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Names a module makes available to its importers.
#[derive(Default)]
struct Exports<'a> {
    defined: Option<&'a BTreeSet<String>>,
    /// Re-exported name -> (target module, symbol in the target).
    named: HashMap<String, (ModuleId, Option<String>)>,
    /// Glob re-export targets.
    globs: Vec<ModuleId>,
}

impl Exports<'_> {
    fn defines(&self, symbol: &str) -> bool {
        self.defined.is_some_and(|d| d.contains(symbol))
    }
}

/// (from, to, kind) identity of a merged edge.
type EdgeKey = (ModuleId, ModuleId, EdgeKind);
/// Import sites, seen-through modules and imported names accumulated for one edge.
type MergedEdge = (BTreeSet<Site>, BTreeSet<ModuleId>, BTreeSet<String>);

struct Resolved {
    from: ModuleId,
    target: ModuleId,
    symbol: Option<String>,
    kind: EdgeKind,
    site: Site,
    names: Vec<String>,
}

/// The specifier exactly as the source spells it.
fn specifier_text(spec: &ImportSpec) -> String {
    match spec {
        ImportSpec::Specifier { specifier, .. } => specifier.clone(),
        ImportSpec::Dotted { module, level, .. } => format!("{}{module}", ".".repeat(*level as usize)),
        ImportSpec::Path { segments, .. } => segments.join("::"),
    }
}

/// The names an import takes, or [`WHOLE_MODULE`] when it takes the module itself.
fn imported_names(import: &Import) -> Vec<String> {
    let names: Vec<String> = match &import.spec {
        ImportSpec::Specifier { names, .. } => names.clone(),
        ImportSpec::Dotted { name, .. } => name.iter().cloned().collect(),
        ImportSpec::Path { .. } => Vec::new(),
    };
    if names.is_empty() || matches!(import.binding, Some(Binding::Glob)) {
        vec![WHOLE_MODULE.to_string()]
    } else {
        names
    }
}

/// Stack size for analysis threads. Plugins walk syntax trees recursively, and generated or
/// minified files can nest tens of thousands of levels deep.
const STACK_SIZE: usize = 256 << 20;

/// Analyze a project with the given language plugins.
pub fn analyze(project: &Project, languages: &[&dyn Language]) -> Result<Graph> {
    let pool = rayon::ThreadPoolBuilder::new()
        .stack_size(STACK_SIZE)
        .thread_name(|i| format!("tangle-{i}"))
        .build()?;
    pool.install(|| analyze_in_pool(project, languages))
}

fn analyze_in_pool(project: &Project, languages: &[&dyn Language]) -> Result<Graph> {
    let mut sessions: Vec<(&'static str, Box<dyn LanguageSession>)> = Vec::new();
    for lang in languages {
        if lang.detect(project) {
            sessions.push((lang.name(), lang.discover(project)?));
        }
    }

    let mut graph = Graph::default();
    let mut offsets = Vec::with_capacity(sessions.len());
    for (lang, session) in &sessions {
        offsets.push(graph.modules.len());
        for decl in session.modules() {
            let id = graph.modules.len();
            graph.modules.push(Module {
                id,
                path: decl.path.clone(),
                name: decl.name.clone(),
                language: lang,
                package: decl.package.clone(),
                complexity: 0,
                test: project.is_test(&decl.path),
            });
        }
    }

    // Extract facts for every module in parallel.
    let mut facts: Vec<FileFacts> = Vec::with_capacity(graph.modules.len());
    for (_, session) in &sessions {
        let extracted: Result<Vec<FileFacts>> = (0..session.modules().len())
            .into_par_iter()
            .map(|local| session.extract(project, local))
            .collect();
        facts.extend(extracted?);
    }
    for (module, f) in graph.modules.iter_mut().zip(&facts) {
        module.complexity = f.complexity;
    }

    // Resolve every import.
    let mut resolved: Vec<Resolved> = Vec::new();
    let mut exports: Vec<Exports<'_>> = (0..graph.modules.len()).map(|_| Exports::default()).collect();
    for (s_idx, (_, session)) in sessions.iter().enumerate() {
        let offset = offsets[s_idx];
        let per_module: Vec<Vec<(usize, Resolution)>> = (0..session.modules().len())
            .into_par_iter()
            .map(|local| {
                facts[offset + local]
                    .imports
                    .iter()
                    .enumerate()
                    .map(|(i, imp)| (i, session.resolve(local, imp)))
                    .collect()
            })
            .collect();
        for (local, results) in per_module.into_iter().enumerate() {
            let from = offset + local;
            exports[from].defined = Some(&facts[from].defined);
            for (i, resolution) in results {
                let imp = &facts[from].imports[i];
                let site = Site {
                    file: graph.modules[from].path.clone(),
                    span: imp.span,
                };
                match resolution {
                    Resolution::Internal { module, symbol } => {
                        let target = offset + module;
                        match &imp.binding {
                            Some(Binding::Name(name)) => {
                                exports[from].named.insert(name.clone(), (target, symbol.clone()));
                            }
                            Some(Binding::Glob) => exports[from].globs.push(target),
                            None => {}
                        }
                        resolved.push(Resolved {
                            from,
                            target,
                            symbol,
                            kind: imp.kind,
                            site,
                            names: imported_names(imp),
                        });
                    }
                    Resolution::External(name) => {
                        graph.external_imports.push(ExternalImport {
                            from,
                            specifier: specifier_text(&imp.spec),
                            package: name.clone(),
                            names: imported_names(imp),
                            kind: imp.kind,
                            site,
                            resolved: true,
                        });
                        graph.externals.entry(from).or_default().insert(name);
                    }
                    Resolution::Unresolved(reason) => {
                        if imp.report_unresolved {
                            let specifier = specifier_text(&imp.spec);
                            graph.external_imports.push(ExternalImport {
                                from,
                                package: specifier.clone(),
                                specifier,
                                names: imported_names(imp),
                                kind: imp.kind,
                                site: site.clone(),
                                resolved: false,
                            });
                            graph.unresolved.push(Diagnostic { site, message: reason });
                        }
                    }
                    Resolution::Ignore => {}
                }
            }
        }
    }

    // Follow re-exports and merge edges.
    let mut merged: BTreeMap<EdgeKey, MergedEdge> = BTreeMap::new();
    for r in resolved {
        let (to, via) = follow(&exports, r.target, r.symbol);
        if to == r.from {
            continue;
        }
        let entry = merged.entry((r.from, to, r.kind)).or_default();
        entry.0.insert(r.site);
        entry.1.extend(via.into_iter().filter(|v| *v != r.from && *v != to));
        entry.2.extend(r.names);
    }
    graph.edges = merged
        .into_iter()
        .map(|((from, to, kind), (sites, via, names))| Edge {
            from,
            to,
            kind,
            sites: sites.into_iter().collect(),
            via: via.into_iter().collect(),
            names: names.into_iter().collect(),
        })
        .collect();
    graph.unresolved.sort_by(|a, b| a.site.cmp(&b.site));
    Ok(graph)
}

/// Follow re-exports from `module` until reaching the module that defines `symbol`.
fn follow(exports: &[Exports<'_>], module: ModuleId, symbol: Option<String>) -> (ModuleId, Vec<ModuleId>) {
    let mut cur = module;
    let mut sym = symbol;
    let mut via = Vec::new();
    let mut seen = HashSet::new();
    while let Some(s) = sym.clone() {
        if !seen.insert((cur, s.clone())) {
            break;
        }
        let ex = &exports[cur];
        if ex.defines(&s) {
            break;
        }
        if let Some((target, target_sym)) = ex.named.get(&s) {
            via.push(cur);
            cur = *target;
            sym = target_sym.clone();
            continue;
        }
        // `export *` / glob re-exports never carry a module's default export.
        if s == "default" {
            break;
        }
        let mut visited = HashSet::new();
        if let Some(target) = ex
            .globs
            .iter()
            .copied()
            .find(|g| provides(exports, *g, &s, &mut visited))
        {
            via.push(cur);
            cur = target;
            continue;
        }
        break;
    }
    (cur, via)
}

/// Whether `module` makes `symbol` available, directly or through glob re-exports.
fn provides(exports: &[Exports<'_>], module: ModuleId, symbol: &str, visited: &mut HashSet<ModuleId>) -> bool {
    if !visited.insert(module) {
        return false;
    }
    let ex = &exports[module];
    ex.defines(symbol)
        || ex.named.contains_key(symbol)
        || ex.globs.iter().any(|g| provides(exports, *g, symbol, visited))
}
