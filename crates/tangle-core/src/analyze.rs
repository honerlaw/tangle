//! Builds the dependency graph from language plugins, including re-export see-through.

use crate::conventions::{Conventions, is_record};
use crate::language::{Binding, FileFacts, Import, ImportSpec, Language, LanguageSession, Resolution};
use crate::model::{
    Diagnostic, Edge, EdgeKind, ExportBinding, ExternalImport, Graph, Module, ModuleId, Site, WHOLE_MODULE,
};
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
    /// Passes names on without using them (`export … from`).
    reexport: bool,
    /// The name a re-export passes on under (`b` in `export { a as b } from`).
    alias: Option<String>,
    /// Runs the module without using an export.
    side_effect: bool,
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

type Sessions = Vec<(&'static str, Box<dyn LanguageSession>)>;

fn analyze_in_pool(project: &Project, languages: &[&dyn Language]) -> Result<Graph> {
    let mut sessions: Sessions = Vec::new();
    for lang in languages {
        if lang.detect(project) {
            sessions.push((lang.name(), lang.discover(project)?));
        }
    }
    let (mut graph, offsets) = declare_modules(project, &sessions);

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
        module.entry |= f.entry;
    }
    mark_loaded(&mut graph, &sessions, &offsets, &facts);

    let mut resolved: Vec<Resolved> = Vec::new();
    let mut exports: Vec<Exports<'_>> = (0..graph.modules.len()).map(|_| Exports::default()).collect();
    for ((_, session), offset) in sessions.iter().zip(&offsets) {
        resolve_session(
            &mut graph,
            &mut exports,
            &mut resolved,
            &facts,
            session.as_ref(),
            *offset,
        );
    }
    let (reached, passed) = merge_edges(&mut graph, &exports, resolved);
    graph.unresolved.sort_by(|a, b| a.site.cmp(&b.site));
    bind_exports(&mut graph, &facts, &reached);
    bind_reexports(&mut graph, &facts, passed);
    Ok(graph)
}

/// A module another loads by path is an entry; a work record is run by nobody now.
fn mark_loaded(graph: &mut Graph, sessions: &Sessions, offsets: &[usize], facts: &[FileFacts]) {
    for ((_, session), offset) in sessions.iter().zip(offsets) {
        for local in 0..session.modules().len() {
            if is_record(&graph.modules[offset + local].path) {
                continue;
            }
            for path in &facts[offset + local].loads {
                if let Resolution::Internal { module, .. } = session.resolve(local, &Import::loading(path)) {
                    graph.modules[offset + module].entry = true;
                }
            }
        }
    }
    for m in graph.modules.iter_mut().filter(|m| is_record(&m.path)) {
        m.entry = false;
    }
}

/// One module per declaration, in session order; returns each session's first module id.
fn declare_modules(project: &Project, sessions: &Sessions) -> (Graph, Vec<usize>) {
    let mut graph = Graph::default();
    let mut offsets = Vec::with_capacity(sessions.len());
    for (lang, session) in sessions {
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
                exports: Vec::new(),
                reexports: Vec::new(),
                entry: false,
            });
        }
    }
    let conventions = Conventions::load(project);
    for m in &mut graph.modules {
        m.entry = conventions.runs(&m.path);
    }
    for ((_, session), offset) in sessions.iter().zip(&offsets) {
        let outside = session.entries(project, &conventions);
        for local in outside.entries {
            graph.modules[offset + local].entry = true;
        }
        graph.outside_packages.extend(outside.packages);
    }
    (graph, offsets)
}

/// Resolve every import of one session's modules.
fn resolve_session<'a>(
    graph: &mut Graph,
    exports: &mut [Exports<'a>],
    resolved: &mut Vec<Resolved>,
    facts: &'a [FileFacts],
    session: &dyn LanguageSession,
    offset: usize,
) {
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
                    let r = internal(&mut exports[from], from, offset + module, symbol, imp, site);
                    resolved.push(r);
                }
                Resolution::External(name) => external(graph, from, imp, site, name),
                Resolution::Unresolved(reason) if imp.report_unresolved => unresolved(graph, from, imp, site, reason),
                Resolution::Unresolved(_) | Resolution::Ignore => {}
            }
        }
    }
}

fn internal(
    exports: &mut Exports<'_>,
    from: ModuleId,
    target: ModuleId,
    symbol: Option<String>,
    imp: &Import,
    site: Site,
) -> Resolved {
    let alias = match &imp.binding {
        Some(Binding::Name(name)) => {
            exports.named.insert(name.clone(), (target, symbol.clone()));
            Some(name.clone())
        }
        Some(Binding::Glob) => {
            exports.globs.push(target);
            None
        }
        None => None,
    };
    Resolved {
        from,
        target,
        symbol,
        kind: imp.kind,
        site,
        names: imported_names(imp),
        reexport: imp.reexport,
        alias,
        side_effect: imp.side_effect,
    }
}

fn external(graph: &mut Graph, from: ModuleId, imp: &Import, site: Site, name: String) {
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

fn unresolved(graph: &mut Graph, from: ModuleId, imp: &Import, site: Site, reason: String) {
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

/// What each module passes on, for an entry's re-exports: they are its public API.
type Passed = BTreeMap<ModuleId, Vec<(Option<String>, Reached)>>;

/// Follow re-exports and merge edges; note which exports an import reaches.
fn merge_edges(graph: &mut Graph, exports: &[Exports<'_>], resolved: Vec<Resolved>) -> (Reached, Passed) {
    let mut reached = Reached::default();
    let mut passed: Passed = BTreeMap::new();
    let mut merged: BTreeMap<EdgeKey, MergedEdge> = BTreeMap::new();
    for r in resolved {
        let (to, via, symbol) = follow(exports, r.target, r.symbol);
        if r.side_effect || is_record(&graph.modules[r.from].path) {
            // Loads the module (the edge stays) but takes none of its names; nor does a work record.
        } else if r.reexport {
            // `export * from` (no name, no alias) passes on everything but `default`.
            let star = symbol.is_none() && r.alias.is_none();
            let mut p = Reached::default();
            p.mark(exports, to, symbol, star);
            passed.entry(r.from).or_default().push((r.alias, p));
        } else {
            reached.mark(exports, to, symbol, false);
        }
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
    (reached, passed)
}

/// Each module's own exports, marked reached when an import takes them.
fn bind_exports(graph: &mut Graph, facts: &[FileFacts], reached: &Reached) {
    for (module, f) in graph.modules.iter_mut().zip(facts) {
        let id = module.id;
        let mut used: HashSet<&str> = f
            .exports
            .iter()
            .filter(|e| reached.takes(id, &e.name))
            .map(|e| e.name.as_str())
            .collect();
        // A used export's signature uses the exported types it names (one level, as knip).
        let shown: Vec<&str> = f
            .exports
            .iter()
            .filter(|e| used.contains(e.name.as_str()))
            .flat_map(|e| e.uses.iter().map(String::as_str))
            .collect();
        used.extend(shown);
        module.exports = f
            .exports
            .iter()
            .map(|e| ExportBinding {
                name: e.name.clone(),
                type_only: e.type_only,
                span: e.span,
                reached: used.contains(e.name.as_str()),
                uses: e.uses.clone(),
            })
            .collect();
    }
}

/// (name passed on, defining module, name there) for each module that re-exports.
fn bind_reexports(graph: &mut Graph, facts: &[FileFacts], passed: Passed) {
    for (module, list) in passed {
        let mut pairs: Vec<(String, ModuleId, String)> = Vec::new();
        for (alias, p) in list {
            let named = p.names.into_iter();
            let whole = p
                .whole
                .into_iter()
                .flat_map(|w| facts[w].exports.iter().map(move |e| (w, e.name.clone())));
            let star = p.star.into_iter().flat_map(|w| {
                facts[w]
                    .exports
                    .iter()
                    .filter(|e| e.name != "default")
                    .map(move |e| (w, e.name.clone()))
            });
            let whole = whole.chain(star);
            for (d, n) in named.chain(whole) {
                pairs.push((alias.clone().unwrap_or_else(|| n.clone()), d, n));
            }
        }
        pairs.sort();
        pairs.dedup();
        graph.modules[module].reexports = pairs;
    }
}

/// The exports imports reach: by name, or every export of a module taken whole.
#[derive(Default)]
struct Reached {
    names: HashSet<(ModuleId, String)>,
    whole: HashSet<ModuleId>,
    /// Taken whole through `export *`, which never passes `default` on.
    star: HashSet<ModuleId>,
}

impl Reached {
    /// An import landed on `module` (after re-exports) naming `symbol`, or the whole module.
    /// `star`: the whole module is taken through `export *`, so without its `default`.
    fn mark(&mut self, exports: &[Exports<'_>], module: ModuleId, symbol: Option<String>, star: bool) {
        let mut todo = vec![(module, symbol, star)];
        while let Some((m, sym, star)) = todo.pop() {
            if let Some(s) = sym {
                self.names.insert((m, s));
                continue;
            }
            // A whole module (`import * as ns`, `require`, `import()`) takes every name it
            // offers, including the ones it only passes on.
            let new = if star {
                !self.whole.contains(&m) && self.star.insert(m)
            } else {
                self.whole.insert(m)
            };
            if !new {
                continue;
            }
            let ex = &exports[m];
            for (name, (target, target_sym)) in &ex.named {
                if star && name == "default" {
                    continue;
                }
                let (to, _, s) = follow(exports, *target, target_sym.clone());
                todo.push((to, s, false));
            }
            todo.extend(ex.globs.iter().map(|g| (*g, None, true)));
        }
    }

    /// Whether the export `name` of `module` is taken.
    fn takes(&self, module: ModuleId, name: &str) -> bool {
        self.whole.contains(&module)
            || (name != "default" && self.star.contains(&module))
            || self.names.contains(&(module, name.to_string()))
    }
}

/// Follow re-exports from `module` until reaching the module that defines `symbol`: that module,
/// the modules seen through, and the symbol's name there (`None` for the whole module).
fn follow(
    exports: &[Exports<'_>],
    module: ModuleId,
    symbol: Option<String>,
) -> (ModuleId, Vec<ModuleId>, Option<String>) {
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
    (cur, via, sym)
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
