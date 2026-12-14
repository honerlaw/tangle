//! Synthetic graphs for rule tests.

use std::path::PathBuf;
use tangle_core::{Config, Edge, EdgeKind, Finding, Graph, Module, Project, Rule, Site, Span, Workspace, run_rules};

/// A graph of `names` (module `n` lives at `n.ts`) with the given edges.
pub fn graph(names: &[&str], edges: &[(usize, usize, EdgeKind)]) -> Graph {
    let modules = names
        .iter()
        .enumerate()
        .map(|(id, n)| Module {
            id,
            path: PathBuf::from(format!("{n}.ts")),
            name: n.to_string(),
            language: "test",
            package: None,
            complexity: 0,
            test: false,
            exports: Vec::new(),
            entry: false,
            reexports: Vec::new(),
        })
        .collect();
    let edges = edges
        .iter()
        .map(|(from, to, kind)| Edge {
            from: *from,
            to: *to,
            kind: *kind,
            sites: vec![Site {
                file: PathBuf::from(format!("{}.ts", names[*from])),
                span: Span {
                    start_line: 1,
                    start_column: 1,
                    end_line: 1,
                    end_column: 2,
                },
            }],
            via: Vec::new(),
            names: Vec::new(),
        })
        .collect();
    Graph {
        modules,
        edges,
        ..Default::default()
    }
}

pub fn config(toml_text: &str) -> Config {
    toml::from_str(toml_text).unwrap()
}

/// A workspace over a synthetic graph: no files are read.
pub fn workspace(g: &Graph, config: &Config) -> Workspace<'static> {
    let files = g.modules.iter().map(|m| m.path.clone()).collect();
    Workspace::with_graph(Project::in_memory(config.clone(), files).unwrap(), g.clone())
}

pub fn try_run(rule: &dyn Rule, g: &Graph, config: &Config) -> anyhow::Result<Vec<Finding>> {
    run_rules(&workspace(g, config), &[rule])
}

pub fn run(rule: &dyn Rule, g: &Graph, config: &Config) -> Vec<Finding> {
    try_run(rule, g, config).unwrap()
}

/// Add an external import of `specifier` (taking `names`, or the whole module when empty)
/// made by module `from`.
pub fn external(g: &mut Graph, from: usize, specifier: &str, names: &[&str], kind: EdgeKind) {
    let names: Vec<String> = if names.is_empty() {
        vec![tangle_core::WHOLE_MODULE.to_string()]
    } else {
        names.iter().map(|n| n.to_string()).collect()
    };
    let line = g.external_imports.len() as u32 + 10;
    g.external_imports.push(tangle_core::ExternalImport {
        from,
        specifier: specifier.to_string(),
        package: specifier.split('/').next().unwrap_or(specifier).to_string(),
        names,
        kind,
        site: Site {
            file: g.modules[from].path.clone(),
            span: Span {
                start_line: line,
                start_column: 1,
                end_line: line,
                end_column: 2,
            },
        },
        resolved: true,
    });
}

/// Set the names imported on every edge from `from` to `to`.
pub fn edge_names(g: &mut Graph, from: usize, to: usize, names: &[&str]) {
    for e in g.edges.iter_mut().filter(|e| e.from == from && e.to == to) {
        e.names = names.iter().map(|n| n.to_string()).collect();
    }
}

pub fn messages(findings: &[Finding]) -> Vec<String> {
    findings.iter().map(|f| f.message.clone()).collect()
}
