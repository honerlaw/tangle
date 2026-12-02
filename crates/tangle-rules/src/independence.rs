//! `independence`: no chain of imports between any two members of a group, as
//! import-linter's `independence` contract.

use crate::chains::{Chains, Hop, locate};
use crate::select::{IgnoreEdge, Sel};
use serde::Deserialize;
use tangle_core::{EdgeKind, Finding, ModuleId, Rule, RuleContext, RuleInfo, Severity, Workspace, fingerprint};

pub const INDEPENDENCE: RuleInfo = RuleInfo {
    id: "independence",
    summary: "A chain of imports between two modules declared independent",
    default_severity: Severity::Error,
    options: &["groups"],
};

const ID: &str = INDEPENDENCE.id;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Group {
    /// Members by module name, each with its descendants.
    #[serde(default)]
    pub modules: Vec<String>,
    /// Members by path glob (one member per glob).
    #[serde(default)]
    pub paths: Vec<String>,
    /// Exact imports to skip, `importer -> imported`.
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Whether a chain through other modules counts (default true).
    #[serde(default)]
    pub indirect: Option<bool>,
    #[serde(default)]
    pub allow_type_only: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IndependenceOptions {
    pub groups: Vec<Group>,
}

pub struct Independence;

impl Rule for Independence {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![INDEPENDENCE]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = ctx.severity(&INDEPENDENCE) else {
            return Ok(Vec::new());
        };
        let opts: IndependenceOptions = ctx.options(ID)?;
        if opts.groups.is_empty() {
            return Ok(Vec::new());
        }
        let graph = ws.graph()?;
        let mut out = Vec::new();
        for group in &opts.groups {
            let members = Sel::list(ID, &group.paths, &group.modules)?;
            if members.len() < 2 {
                anyhow::bail!("[rules.{ID}]: a group needs at least two members");
            }
            let sets: Vec<Vec<ModuleId>> = members
                .iter()
                .map(|m| m.members(ID, graph))
                .collect::<anyhow::Result<_>>()?;
            let ignore: Vec<IgnoreEdge> = group
                .ignore
                .iter()
                .map(|t| IgnoreEdge::parse(ID, t))
                .collect::<anyhow::Result<_>>()?;
            for ig in &ignore {
                if !graph
                    .edges
                    .iter()
                    .any(|e| ig.matches_edge(&graph.modules[e.from], &graph.modules[e.to]))
                {
                    anyhow::bail!("[rules.{ID}]: ignore `{}` matches no import", ig.text);
                }
            }
            let indirect = group.indirect.unwrap_or(true);
            let chains = Chains::new(graph, |i| {
                let e = &graph.edges[i];
                let skipped_type = e.kind == EdgeKind::TypeOnly && group.allow_type_only;
                let ignored = ignore
                    .iter()
                    .any(|ig| ig.matches_edge(&graph.modules[e.from], &graph.modules[e.to]));
                !skipped_type && !ignored
            });
            let reason = group.reason.as_deref().map(|r| format!(": {r}")).unwrap_or_default();
            for (i, from) in members.iter().enumerate() {
                for (j, to) in members.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let targets: Vec<ModuleId> = sets[j].iter().copied().filter(|t| !sets[i].contains(t)).collect();
                    let found = if indirect {
                        chains.shortest(&sets[i], |m| targets.contains(&m))
                    } else {
                        // Direct only: a one-edge chain.
                        sets[i].iter().find_map(|s| {
                            chains
                                .shortest(&[*s], |m| targets.contains(&m))
                                .filter(|(_, edges)| edges.len() == 1)
                        })
                    };
                    let Some((_, edges)) = found else { continue };
                    let hops: Vec<Hop> = edges.into_iter().map(Hop::Edge).collect();
                    let (location, related, chain) = locate(graph, &hops);
                    let reach = chains.reaching(&targets);
                    let sources: Vec<String> = sets[i]
                        .iter()
                        .filter(|s| reach[**s])
                        .map(|s| graph.modules[*s].name.clone())
                        .collect();
                    let how = if hops.len() == 1 {
                        format!("({chain})")
                    } else {
                        format!("(through {chain})")
                    };
                    out.push(Finding {
                        rule_id: ID.into(),
                        severity,
                        message: format!(
                            "`{}` and `{}` are independent, but `{}` imports `{}`{reason} {how}",
                            from.label(),
                            to.label(),
                            from.label(),
                            to.label()
                        ),
                        location,
                        related,
                        fingerprint: fingerprint(ID, &[format!("chain:{}->{}", from.label(), to.label())]),
                        metric: Some(sources.len() as f64),
                        members: sources,
                        quantity: None,
                    });
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::Independence;
    use crate::testutil::{config, graph, messages, run, try_run};
    use tangle_core::EdgeKind::{Runtime as R, TypeOnly as T};

    const FLEET: &[&str] = &[
        "app.crawl.box.run",         // 0
        "app.crawl.coordinator.api", // 1
        "app.crawl.enricher.main",   // 2
        "app.shared.config",         // 3
        "app.crawl.coordinator.db",  // 4
    ];
    const GROUP: &str = r#"[rules.independence]
groups = [{ modules = ["app.crawl.box", "app.crawl.coordinator", "app.crawl.enricher"] }]"#;

    #[test]
    fn shared_dependencies_are_fine_but_chains_between_members_are_not() {
        // Every member importing shared code is legal.
        let g = graph(FLEET, &[(0, 3, R), (1, 3, R), (2, 3, R)]);
        assert!(run(&Independence, &g, &config(GROUP)).is_empty());
        // box → shared → coordinator is a chain between two members, even type-only.
        let g = graph(FLEET, &[(0, 3, R), (3, 4, T)]);
        let f = run(&Independence, &g, &config(GROUP));
        assert_eq!(
            messages(&f),
            [
                "`app.crawl.box` and `app.crawl.coordinator` are independent, but `app.crawl.box` imports `app.crawl.coordinator` (through `app.crawl.box.run` → `app.shared.config` → `app.crawl.coordinator.db`)"
            ]
        );
        // The same graph with type-only imports allowed, or the edge ignored, is clean.
        let allowed = GROUP.replace("] }]", r#"], allow-type-only = true }]"#);
        assert!(run(&Independence, &g, &config(&allowed)).is_empty());
        let ignored = GROUP.replace(
            "] }]",
            r#"], ignore = ["app.shared.config -> app.crawl.coordinator.db"] }]"#,
        );
        assert!(run(&Independence, &g, &config(&ignored)).is_empty());
    }

    #[test]
    fn both_directions_are_reported_separately() {
        let g = graph(FLEET, &[(0, 2, R), (2, 0, R)]);
        let f = run(&Independence, &g, &config(GROUP));
        assert_eq!(f.len(), 2);
        assert_ne!(f[0].fingerprint, f[1].fingerprint);
    }

    #[test]
    fn misconfigured_groups_are_errors() {
        let g = graph(FLEET, &[(0, 3, R)]);
        let e = |toml: &str| format!("{:#}", try_run(&Independence, &g, &config(toml)).unwrap_err());
        assert!(e("[rules.independence]\ngroups = [{ modules = [\"app.crawl.box\"] }]").contains("at least two"));
        assert!(
            e("[rules.independence]\ngroups = [{ modules = [\"app.crawl.box\", \"app.nope\"] }]")
                .contains("matches no module")
        );
        assert!(e(&GROUP.replace("] }]", r#"], ignore = ["app.a -> app.b"] }]"#)).contains("matches no import"));
    }
}
