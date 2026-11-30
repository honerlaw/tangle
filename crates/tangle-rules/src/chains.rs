//! Shortest import chains between module sets, for the indirect ban and independence rules.

use std::collections::VecDeque;
use tangle_core::{Graph, ModuleId, RelatedLocation, Site};

/// The import graph restricted to the edges one rule entry counts.
pub struct Chains<'g> {
    graph: &'g Graph,
    /// Outgoing (target, edge index), sorted so searches are deterministic.
    adj: Vec<Vec<(ModuleId, usize)>>,
    radj: Vec<Vec<ModuleId>>,
}

/// One step of a chain: an edge, or the final external import.
pub enum Hop {
    Edge(usize),
    External {
        from: ModuleId,
        specifier: String,
        site: Site,
    },
}

impl<'g> Chains<'g> {
    /// Keep the edges for which `keep(edge index)` holds.
    pub fn new(graph: &'g Graph, keep: impl Fn(usize) -> bool) -> Self {
        let n = graph.modules.len();
        let mut adj = vec![Vec::new(); n];
        let mut radj = vec![Vec::new(); n];
        for (i, e) in graph.edges.iter().enumerate() {
            if e.from != e.to && keep(i) {
                adj[e.from].push((e.to, i));
                radj[e.to].push(e.from);
            }
        }
        for list in &mut adj {
            list.sort();
            list.dedup_by_key(|(to, _)| *to);
        }
        Chains { graph, adj, radj }
    }

    /// The shortest chain of edges from any of `sources` to a module where `is_target` holds
    /// (a source itself counts, with an empty chain). Returns the module reached and the edges.
    pub fn shortest(
        &self,
        sources: &[ModuleId],
        is_target: impl Fn(ModuleId) -> bool,
    ) -> Option<(ModuleId, Vec<usize>)> {
        let n = self.graph.modules.len();
        let mut parent: Vec<Option<(ModuleId, usize)>> = vec![None; n];
        let mut seen = vec![false; n];
        let mut queue = VecDeque::new();
        for &s in sources {
            if !seen[s] {
                seen[s] = true;
                queue.push_back(s);
            }
        }
        while let Some(m) = queue.pop_front() {
            if is_target(m) {
                let mut edges = Vec::new();
                let mut cur = m;
                while let Some((prev, e)) = parent[cur] {
                    edges.push(e);
                    cur = prev;
                }
                edges.reverse();
                return Some((m, edges));
            }
            for &(to, e) in &self.adj[m] {
                if !seen[to] {
                    seen[to] = true;
                    parent[to] = Some((m, e));
                    queue.push_back(to);
                }
            }
        }
        None
    }

    /// Modules with a chain (possibly empty) to any of `targets`.
    pub fn reaching(&self, targets: &[ModuleId]) -> Vec<bool> {
        let mut seen = vec![false; self.graph.modules.len()];
        let mut queue: VecDeque<ModuleId> = VecDeque::new();
        for &t in targets {
            if !seen[t] {
                seen[t] = true;
                queue.push_back(t);
            }
        }
        while let Some(m) = queue.pop_front() {
            for &p in &self.radj[m] {
                if !seen[p] {
                    seen[p] = true;
                    queue.push_back(p);
                }
            }
        }
        seen
    }
}

/// Where a chain is reported (its first import) and the rest of it as related locations.
pub fn locate(graph: &Graph, hops: &[Hop]) -> (Site, Vec<RelatedLocation>, String) {
    let mut sites = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for hop in hops {
        match hop {
            Hop::Edge(i) => {
                let e = &graph.edges[*i];
                if names.is_empty() {
                    names.push(graph.modules[e.from].name.clone());
                }
                names.push(graph.modules[e.to].name.clone());
                sites.push((
                    e.sites[0].clone(),
                    format!(
                        "`{}` imports `{}`",
                        graph.modules[e.from].name, graph.modules[e.to].name
                    ),
                ));
            }
            Hop::External { from, specifier, site } => {
                if names.is_empty() {
                    names.push(graph.modules[*from].name.clone());
                }
                names.push(specifier.clone());
                sites.push((
                    site.clone(),
                    format!("`{}` imports `{specifier}`", graph.modules[*from].name),
                ));
            }
        }
    }
    let chain = names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(" → ");
    let mut iter = sites.into_iter();
    let (first, _) = iter.next().expect("a chain has at least one hop");
    let related = iter.map(|(site, message)| RelatedLocation { site, message }).collect();
    (first, related, chain)
}
