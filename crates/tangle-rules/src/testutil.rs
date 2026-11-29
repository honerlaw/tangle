//! Synthetic graphs for rule tests.

use std::path::PathBuf;
use tangle_core::{Config, Edge, EdgeKind, Finding, Graph, Module, Rule, Site, Span, run_rules};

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

pub fn run(rule: &dyn Rule, g: &Graph, config: &Config) -> Vec<Finding> {
    run_rules(g, config, &[rule]).unwrap()
}
