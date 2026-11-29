//! Coupling metrics per module, with per-directory and per-package roll-ups.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tangle_core::{Graph, ModuleId};

/// Metrics for one module. Counts are of distinct modules, over every edge kind.
#[derive(Debug, Clone, Serialize)]
pub struct ModuleMetrics {
    pub path: PathBuf,
    pub name: String,
    /// Non-test modules that import this one (afferent coupling, Ca).
    pub fan_in: usize,
    /// Test modules that import this one (not part of `fan_in`).
    pub test_fan_in: usize,
    /// Modules this one imports (efferent coupling, Ce).
    pub fan_out: usize,
    /// Ce / (Ca + Ce): 0 = maximally stable, 1 = maximally unstable.
    pub instability: f64,
    /// Branch-and-nesting complexity of the file.
    pub complexity: u32,
    /// complexity × (fan_in + fan_out).
    pub hotspot: u64,
    /// Distinct modules that importers reach *through* this one by re-export see-through.
    pub barrel_fan_out: usize,
}

/// Coupling between groups of modules (directories or packages).
#[derive(Debug, Clone, Serialize)]
pub struct GroupMetrics {
    pub name: String,
    pub modules: usize,
    /// Other groups that import this group.
    pub fan_in: usize,
    /// Other groups this group imports.
    pub fan_out: usize,
    pub instability: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Metrics {
    pub modules: Vec<ModuleMetrics>,
    pub directories: Vec<GroupMetrics>,
    pub packages: Vec<GroupMetrics>,
}

fn instability(fan_in: usize, fan_out: usize) -> f64 {
    if fan_in + fan_out == 0 {
        0.0
    } else {
        fan_out as f64 / (fan_in + fan_out) as f64
    }
}

/// Distinct neighbours of every module.
pub struct Neighbours {
    /// Non-test importers.
    pub incoming: Vec<BTreeSet<ModuleId>>,
    pub test_incoming: Vec<BTreeSet<ModuleId>>,
    pub outgoing: Vec<BTreeSet<ModuleId>>,
    /// Final targets reached through each module by see-through.
    pub through: Vec<BTreeSet<ModuleId>>,
}

pub fn neighbours(graph: &Graph) -> Neighbours {
    let n = graph.modules.len();
    let mut nb = Neighbours {
        incoming: vec![BTreeSet::new(); n],
        test_incoming: vec![BTreeSet::new(); n],
        outgoing: vec![BTreeSet::new(); n],
        through: vec![BTreeSet::new(); n],
    };
    for e in &graph.edges {
        nb.outgoing[e.from].insert(e.to);
        if graph.modules[e.from].test {
            nb.test_incoming[e.to].insert(e.from);
        } else {
            nb.incoming[e.to].insert(e.from);
        }
        for v in &e.via {
            nb.through[*v].insert(e.to);
        }
    }
    nb
}

fn group_metrics(graph: &Graph, group_of: impl Fn(ModuleId) -> Option<String>) -> Vec<GroupMetrics> {
    let mut members: BTreeMap<String, usize> = BTreeMap::new();
    for m in &graph.modules {
        if let Some(g) = group_of(m.id) {
            *members.entry(g).or_default() += 1;
        }
    }
    let mut fan_in: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut fan_out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for e in &graph.edges {
        let (Some(a), Some(b)) = (group_of(e.from), group_of(e.to)) else {
            continue;
        };
        if graph.modules[e.from].test {
            continue;
        }
        if a != b {
            fan_out.entry(a.clone()).or_default().insert(b.clone());
            fan_in.entry(b).or_default().insert(a);
        }
    }
    members
        .into_iter()
        .map(|(name, modules)| {
            let i = fan_in.get(&name).map_or(0, BTreeSet::len);
            let o = fan_out.get(&name).map_or(0, BTreeSet::len);
            GroupMetrics {
                name,
                modules,
                fan_in: i,
                fan_out: o,
                instability: instability(i, o),
            }
        })
        .collect()
}

pub fn compute(graph: &Graph) -> Metrics {
    let nb = neighbours(graph);
    let modules = graph
        .modules
        .iter()
        .map(|m| {
            let fan_in = nb.incoming[m.id].len();
            let fan_out = nb.outgoing[m.id].len();
            ModuleMetrics {
                path: m.path.clone(),
                name: m.name.clone(),
                fan_in,
                test_fan_in: nb.test_incoming[m.id].len(),
                fan_out,
                instability: instability(fan_in, fan_out),
                complexity: m.complexity,
                hotspot: u64::from(m.complexity) * (fan_in + fan_out) as u64,
                barrel_fan_out: nb.through[m.id].len(),
            }
        })
        .collect();
    let dir = |id: ModuleId| {
        Some(
            graph.modules[id]
                .path
                .parent()
                .unwrap_or(Path::new(""))
                .to_string_lossy()
                .replace('\\', "/"),
        )
    };
    let package = |id: ModuleId| graph.modules[id].package.clone();
    Metrics {
        modules,
        directories: group_metrics(graph, dir),
        packages: group_metrics(graph, package),
    }
}
