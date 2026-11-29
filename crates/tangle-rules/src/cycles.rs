//! Import cycles, classified by the weakest edge kind they need.

use std::collections::{BTreeSet, HashSet, VecDeque};
use tangle_core::{
    EdgeKind, Finding, Graph, ModuleId, RelatedLocation, Rule, RuleContext, RuleInfo, Severity, fingerprint,
};

pub const RUNTIME: RuleInfo = RuleInfo {
    id: "cycle-runtime",
    summary: "Modules import each other at runtime (import-order bugs, tangled design)",
    default_severity: Severity::Error,
};
pub const DEFERRED: RuleInfo = RuleInfo {
    id: "cycle-deferred",
    summary: "An import cycle that exists only because of a lazy/dynamic import",
    default_severity: Severity::Error,
};
pub const TYPE_ONLY: RuleInfo = RuleInfo {
    id: "cycle-type-only",
    summary: "An import cycle that exists only through type-only imports",
    default_severity: Severity::Error,
};

pub struct Cycles;

impl Rule for Cycles {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![RUNTIME, DEFERRED, TYPE_ONLY]
    }

    fn check(&self, graph: &Graph, ctx: &RuleContext<'_>) -> Vec<Finding> {
        let mut findings = Vec::new();
        let mut previous: HashSet<BTreeSet<ModuleId>> = HashSet::new();
        for (info, kind) in [
            (RUNTIME, EdgeKind::Runtime),
            (DEFERRED, EdgeKind::Deferred),
            (TYPE_ONLY, EdgeKind::TypeOnly),
        ] {
            let adj = graph.adjacency(kind);
            let sccs: Vec<BTreeSet<ModuleId>> = tarjan(&adj).into_iter().filter(|c| c.len() > 1).collect();
            let severity = ctx.severity(&info);
            for scc in &sccs {
                if previous.contains(scc) {
                    continue; // already reported under a stronger kind
                }
                if let Some(sev) = severity {
                    findings.push(report(graph, &adj, scc, info, sev));
                }
            }
            previous.extend(sccs);
        }
        findings
    }
}

fn report(
    graph: &Graph,
    adj: &[Vec<(ModuleId, usize)>],
    scc: &BTreeSet<ModuleId>,
    info: RuleInfo,
    severity: Severity,
) -> Finding {
    let anchor = *scc
        .iter()
        .min_by(|a, b| graph.modules[**a].path.cmp(&graph.modules[**b].path))
        .expect("scc is non-empty");
    let required = match info.id {
        "cycle-deferred" => Some(EdgeKind::Deferred),
        "cycle-type-only" => Some(EdgeKind::TypeOnly),
        _ => None,
    };
    let cycle = shortest_cycle(graph, adj, scc, anchor, required);
    let names: Vec<&str> = cycle
        .iter()
        .map(|e| graph.modules[graph.edges[*e].from].name.as_str())
        .chain(std::iter::once(graph.modules[anchor].name.as_str()))
        .collect();
    let label = match info.id {
        "cycle-runtime" => "Runtime import cycle",
        "cycle-deferred" => "Import cycle through a deferred import",
        _ => "Import cycle through type-only imports",
    };
    let mut message = format!("{label} between {} modules: {}", scc.len(), names.join(" → "));
    if cycle.len() < scc.len() {
        message.push_str(&format!(" (shortest of the cycles among {} modules)", scc.len()));
    }
    if let Some(kind) = required
        && let Some(weak) = cycle.iter().find(|e| graph.edges[**e].kind == kind)
    {
        let e = &graph.edges[*weak];
        let what = if kind == EdgeKind::Deferred {
            "deferred"
        } else {
            "type-only"
        };
        message.push_str(&format!(
            "; the {what} import is {} → {}",
            graph.modules[e.from].name, graph.modules[e.to].name
        ));
    }
    let first = &graph.edges[cycle[0]];
    let related = cycle
        .iter()
        .skip(1)
        .map(|e| {
            let edge = &graph.edges[*e];
            RelatedLocation {
                site: edge.sites[0].clone(),
                message: format!(
                    "{} imports {}",
                    graph.modules[edge.from].name, graph.modules[edge.to].name
                ),
            }
        })
        .collect();
    let parts: Vec<String> = scc
        .iter()
        .map(|m| graph.modules[*m].path.to_string_lossy().into_owned())
        .collect();
    Finding {
        rule_id: info.id,
        severity,
        message,
        location: first.sites[0].clone(),
        related,
        fingerprint: fingerprint(info.id, &parts),
    }
}

/// Edge indices of a shortest closed walk through `anchor` inside `scc`. When `required`
/// is set, the walk must use at least one edge of exactly that kind, so a deferred or
/// type-only cycle is shown through the import that makes it one.
fn shortest_cycle(
    graph: &Graph,
    adj: &[Vec<(ModuleId, usize)>],
    scc: &BTreeSet<ModuleId>,
    anchor: ModuleId,
    required: Option<EdgeKind>,
) -> Vec<usize> {
    // State = (node, whether a `required`-kind edge has been used so far).
    let state = |node: ModuleId, used: bool| node * 2 + usize::from(used);
    let mut parent: Vec<Option<(usize, usize)>> = vec![None; adj.len() * 2];
    let mut seen = vec![false; adj.len() * 2];
    let start = state(anchor, required.is_none());
    let mut queue = VecDeque::from([start]);
    seen[start] = true;
    while let Some(cur) = queue.pop_front() {
        let (node, used) = (cur / 2, cur % 2 == 1);
        for &(next, edge) in &adj[node] {
            if !scc.contains(&next) {
                continue;
            }
            let next_used = used || Some(graph.edges[edge].kind) == required;
            if next == anchor && next_used {
                let mut path = vec![edge];
                let mut at = cur;
                while let Some((prev, e)) = parent[at] {
                    path.push(e);
                    at = prev;
                }
                path.reverse();
                return path;
            }
            let ns = state(next, next_used);
            if !seen[ns] {
                seen[ns] = true;
                parent[ns] = Some((cur, edge));
                queue.push_back(ns);
            }
        }
    }
    match required {
        Some(_) => shortest_cycle(graph, adj, scc, anchor, None),
        None => unreachable!("every node of a non-trivial SCC lies on a cycle"),
    }
}

/// Iterative Tarjan strongly connected components.
pub fn tarjan(adj: &[Vec<(ModuleId, usize)>]) -> Vec<BTreeSet<ModuleId>> {
    let n = adj.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut next_index = 0;
    let mut out = Vec::new();
    for start in 0..n {
        if index[start] != usize::MAX {
            continue;
        }
        let mut call: Vec<(ModuleId, usize)> = vec![(start, 0)];
        index[start] = next_index;
        low[start] = next_index;
        next_index += 1;
        stack.push(start);
        on_stack[start] = true;
        while let Some(top) = call.len().checked_sub(1) {
            let (v, i) = call[top];
            if i < adj[v].len() {
                let w = adj[v][i].0;
                call[top].1 += 1;
                if index[w] == usize::MAX {
                    index[w] = next_index;
                    low[w] = next_index;
                    next_index += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(parent, _)) = call.last() {
                    low[parent] = low[parent].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = BTreeSet::new();
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        comp.insert(w);
                        if w == v {
                            break;
                        }
                    }
                    out.push(comp);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::tarjan;
    use std::collections::BTreeSet;

    fn adj(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<(usize, usize)>> {
        let mut a = vec![Vec::new(); n];
        for (i, (f, t)) in edges.iter().enumerate() {
            a[*f].push((*t, i));
        }
        a
    }

    #[test]
    fn finds_components() {
        let a = adj(6, &[(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 3), (5, 5)]);
        let mut sccs: Vec<BTreeSet<usize>> = tarjan(&a).into_iter().filter(|c| c.len() > 1).collect();
        sccs.sort();
        assert_eq!(sccs, vec![[0, 1, 2].into(), [3, 4].into()]);
    }

    use super::Cycles;
    use std::path::PathBuf;
    use tangle_core::{Config, Edge, EdgeKind, Graph, Module, Rule, Site, Span, run_rules};

    fn graph(names: &[&str], edges: &[(usize, usize, EdgeKind)]) -> Graph {
        let modules = names
            .iter()
            .enumerate()
            .map(|(id, n)| Module {
                id,
                path: PathBuf::from(format!("{n}.ts")),
                name: n.to_string(),
                language: "test",
                package: None,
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

    fn check(g: &Graph, config: &Config) -> Vec<tangle_core::Finding> {
        let rules: Vec<&dyn Rule> = vec![&Cycles];
        run_rules(g, config, &rules)
    }

    #[test]
    fn reports_shortest_cycle_of_a_larger_component() {
        use EdgeKind::Runtime as R;
        // Component {a, b, c}; the shortest cycle through `a` is a → c → a.
        let g = graph(&["a", "b", "c"], &[(0, 1, R), (1, 2, R), (2, 0, R), (0, 2, R)]);
        let f = check(&g, &Config::default());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule_id, "cycle-runtime");
        assert!(
            f[0].message
                .starts_with("Runtime import cycle between 3 modules: a → c → a"),
            "{}",
            f[0].message
        );
        assert!(f[0].message.contains("shortest of the cycles among 3 modules"));
    }

    #[test]
    fn classifies_by_weakest_edge_and_shows_it() {
        use EdgeKind::{Deferred as D, Runtime as R, TypeOnly as T};
        // {a,b} runtime cycle; c joins it only through a deferred edge; d only via type-only.
        let g = graph(
            &["a", "b", "c", "d"],
            &[(0, 1, R), (1, 0, R), (1, 2, R), (2, 0, D), (2, 3, R), (3, 2, T)],
        );
        let f = check(&g, &Config::default());
        let ids: Vec<&str> = f.iter().map(|x| x.rule_id).collect();
        assert_eq!(f.len(), 3, "{ids:?}");
        let deferred = f.iter().find(|x| x.rule_id == "cycle-deferred").unwrap();
        assert!(
            deferred.message.contains("the deferred import is c → a"),
            "{}",
            deferred.message
        );
        let type_only = f.iter().find(|x| x.rule_id == "cycle-type-only").unwrap();
        assert!(
            type_only.message.contains("the type-only import is d → c"),
            "{}",
            type_only.message
        );
        assert!(f.iter().any(|x| x.rule_id == "cycle-runtime"));
    }

    #[test]
    fn same_component_is_not_reported_twice() {
        use EdgeKind::{Deferred as D, Runtime as R};
        let g = graph(&["a", "b"], &[(0, 1, R), (1, 0, R), (1, 0, D)]);
        let f = check(&g, &Config::default());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule_id, "cycle-runtime");
    }

    #[test]
    fn fingerprint_ignores_lines_and_order() {
        use EdgeKind::Runtime as R;
        let a = check(&graph(&["a", "b"], &[(0, 1, R), (1, 0, R)]), &Config::default());
        let mut g = graph(&["a", "b"], &[(1, 0, R), (0, 1, R)]);
        g.edges[0].sites[0].span.start_line = 40;
        let b = check(&g, &Config::default());
        assert_eq!(a[0].fingerprint, b[0].fingerprint);
    }

    #[test]
    fn deep_chains_do_not_overflow() {
        let n = 200_000;
        let edges: Vec<(usize, usize)> = (0..n - 1).map(|i| (i, i + 1)).chain([(n - 1, 0)]).collect();
        let sccs = tarjan(&adj(n, &edges));
        assert_eq!(sccs.iter().filter(|c| c.len() > 1).count(), 1);
    }
}
