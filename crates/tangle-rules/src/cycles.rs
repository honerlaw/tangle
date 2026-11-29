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
    let cycle = shortest_cycle(adj, scc, anchor);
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

/// Edge indices of a shortest cycle through `anchor`, staying inside `scc`.
fn shortest_cycle(adj: &[Vec<(ModuleId, usize)>], scc: &BTreeSet<ModuleId>, anchor: ModuleId) -> Vec<usize> {
    let mut parent: Vec<Option<(ModuleId, usize)>> = vec![None; adj.len()];
    let mut seen = vec![false; adj.len()];
    let mut queue = VecDeque::from([anchor]);
    seen[anchor] = true;
    while let Some(node) = queue.pop_front() {
        for &(next, edge) in &adj[node] {
            if !scc.contains(&next) {
                continue;
            }
            if next == anchor {
                let mut path = vec![edge];
                let mut cur = node;
                while let Some((prev, e)) = parent[cur] {
                    path.push(e);
                    cur = prev;
                }
                path.reverse();
                return path;
            }
            if !seen[next] {
                seen[next] = true;
                parent[next] = Some((node, edge));
                queue.push_back(next);
            }
        }
    }
    unreachable!("every node of a non-trivial SCC lies on a cycle")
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

    #[test]
    fn deep_chains_do_not_overflow() {
        let n = 200_000;
        let edges: Vec<(usize, usize)> = (0..n - 1).map(|i| (i, i + 1)).chain([(n - 1, 0)]).collect();
        let sccs = tarjan(&adj(n, &edges));
        assert_eq!(sccs.iter().filter(|c| c.len() > 1).count(), 1);
    }
}
