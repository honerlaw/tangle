//! Threshold rules over per-module metrics: `coupling`, `barrel-fan-out` and `hotspots`.

use crate::metrics::{self, ModuleMetrics};
use serde::Deserialize;
use tangle_core::{Finding, Module, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};

pub const COUPLING: RuleInfo = RuleInfo {
    id: "coupling",
    summary: "Module imports too many modules, or is a god module (high fan-in and fan-out)",
    default_severity: Severity::Error,
    options: &["max-fan-out", "god-fan-in", "god-fan-out"],
};
pub const BARREL_FAN_OUT: RuleInfo = RuleInfo {
    id: "barrel-fan-out",
    summary: "Re-export facade that importers see through to too many modules",
    default_severity: Severity::Error,
    options: &["max"],
};
pub const HOTSPOTS: RuleInfo = RuleInfo {
    id: "hotspots",
    summary: "Complex and highly coupled file (complexity x (fan-in + fan-out))",
    default_severity: Severity::Error,
    options: &["max-score", "min-complexity"],
};

/// `[rules.coupling]`.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct CouplingOptions {
    /// Report a module that imports more distinct modules than this.
    pub max_fan_out: usize,
    /// Report a module imported by at least `god-fan-in` modules that itself imports at least
    /// `god-fan-out` modules: a hub everything depends on and that depends on everything.
    pub god_fan_in: usize,
    pub god_fan_out: usize,
}

impl Default for CouplingOptions {
    fn default() -> Self {
        CouplingOptions {
            max_fan_out: 40,
            god_fan_in: 30,
            god_fan_out: 20,
        }
    }
}

/// `[rules.barrel-fan-out]`.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct BarrelOptions {
    /// Report a module through which importers reach more distinct modules than this.
    pub max: usize,
}

impl Default for BarrelOptions {
    fn default() -> Self {
        BarrelOptions { max: 30 }
    }
}

/// `[rules.hotspots]`.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct HotspotOptions {
    /// Report a file whose complexity x (fan-in + fan-out) exceeds this...
    pub max_score: u64,
    /// ...and whose complexity is at least this (a simple file imported everywhere is not a
    /// hotspot, however high its score).
    pub min_complexity: u32,
}

impl Default for HotspotOptions {
    fn default() -> Self {
        HotspotOptions {
            max_score: 2_000,
            min_complexity: 25,
        }
    }
}

/// The start of a module's file: where a whole-module finding is reported.
pub fn file_site(module: &Module) -> Site {
    Site {
        file: module.path.clone(),
        span: Span {
            start_line: 1,
            start_column: 1,
            end_line: 1,
            end_column: 1,
        },
    }
}

/// A whole-module finding. `metric` is the module's own contribution — what a change to this
/// file moves — so a baselined finding is only "worsened" by edits to the module itself.
fn finding(info: &RuleInfo, severity: Severity, module: &Module, kind: &str, message: String, metric: f64) -> Finding {
    let path = module.path.to_string_lossy().replace('\\', "/");
    Finding {
        rule_id: info.id.into(),
        severity,
        message,
        location: file_site(module),
        related: Vec::new(),
        fingerprint: fingerprint(info.id, &[kind.to_string(), path]),
        metric: Some(metric),
        members: Vec::new(),
        quantity: None,
    }
}

/// The `coupling`, `barrel-fan-out` and `hotspots` rules.
pub struct Structure;

impl Rule for Structure {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![COUPLING, BARREL_FAN_OUT, HOTSPOTS]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let graph = ws.graph()?;
        let coupling = ctx.severity(&COUPLING);
        let barrel = ctx.severity(&BARREL_FAN_OUT);
        let hotspot = ctx.severity(&HOTSPOTS);
        if coupling.is_none() && barrel.is_none() && hotspot.is_none() {
            return Ok(Vec::new());
        }
        let c: CouplingOptions = ctx.options(COUPLING.id)?;
        let b: BarrelOptions = ctx.options(BARREL_FAN_OUT.id)?;
        let h: HotspotOptions = ctx.options(HOTSPOTS.id)?;
        let m = metrics::compute(graph);
        let mut out = Vec::new();
        for (module, mm) in graph.modules.iter().zip(&m.modules) {
            let ModuleMetrics {
                fan_in,
                fan_out,
                barrel_fan_out,
                hotspot: score,
                complexity,
                ..
            } = *mm;
            if let Some(sev) = coupling {
                if fan_out > c.max_fan_out {
                    out.push(finding(
                        &COUPLING,
                        sev,
                        module,
                        "fan-out",
                        format!(
                            "`{}` imports {fan_out} modules (max {}); split it or depend on fewer modules",
                            module.name, c.max_fan_out
                        ),
                        fan_out as f64,
                    ));
                }
                if fan_in >= c.god_fan_in && fan_out >= c.god_fan_out {
                    out.push(finding(
                        &COUPLING,
                        sev,
                        module,
                        "god",
                        format!(
                            "`{}` is a god module: imported by {fan_in} modules and importing {fan_out} \
                             (limits {} / {}); everything that uses it depends on all of its dependencies",
                            module.name, c.god_fan_in, c.god_fan_out
                        ),
                        // Worsened by its own imports, not by new importers.
                        fan_out as f64,
                    ));
                }
            }
            if let Some(sev) = barrel
                && barrel_fan_out > b.max
            {
                out.push(finding(
                    &BARREL_FAN_OUT,
                    sev,
                    module,
                    "barrel",
                    format!(
                        "`{}` re-exports {barrel_fan_out} modules that importers reach through it (max {}); \
                         import from the defining modules or split the facade",
                        module.name, b.max
                    ),
                    // Worsened by the facade re-exporting more, not by importers using more of it.
                    fan_out as f64,
                ));
            }
            if let Some(sev) = hotspot
                && score > h.max_score
                && complexity >= h.min_complexity
            {
                out.push(finding(
                    &HOTSPOTS,
                    sev,
                    module,
                    "hotspot",
                    format!(
                        "`{}` is a hotspot: complexity {complexity} x coupling {} = {score} (max {}); \
                         simplify it or reduce its dependents and dependencies",
                        module.name,
                        fan_in + fan_out,
                        h.max_score
                    ),
                    // Worsened by the file getting more complex, not by new importers.
                    complexity as f64,
                ));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::Structure;
    use crate::testutil::{config, graph, run};
    use tangle_core::EdgeKind::{Runtime as R, TypeOnly as T};

    #[test]
    fn fan_out_and_god_modules() {
        // hub imports a, b, c and is imported by d, e.
        let mut edges = vec![(0, 1, R), (0, 2, R), (0, 3, T), (4, 0, R), (5, 0, R)];
        edges.push((0, 1, T)); // a second edge to the same module counts once
        let g = graph(&["hub", "a", "b", "c", "d", "e"], &edges);
        let cfg = config(
            "[rules.coupling]\nmax-fan-out = 2\ngod-fan-in = 2\ngod-fan-out = 3\n[rules.hotspots]\nseverity = \"off\"",
        );
        let f = run(&Structure, &g, &cfg);
        let msgs: Vec<&str> = f.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(f.len(), 2, "{msgs:?}");
        assert!(msgs[0].starts_with("`hub` imports 3 modules (max 2)"), "{msgs:?}");
        assert!(
            msgs[1].starts_with("`hub` is a god module: imported by 2 modules and importing 3"),
            "{msgs:?}"
        );
        assert_eq!(f[0].metric, Some(3.0));
        assert_ne!(f[0].fingerprint, f[1].fingerprint);
        // Below the defaults: nothing.
        assert!(run(&Structure, &g, &Default::default()).is_empty());
    }

    #[test]
    fn test_importers_do_not_count_toward_fan_in() {
        // hub is imported by d and e; e is a test.
        let mut g = graph(
            &["hub", "a", "b", "d", "e"],
            &[(0, 1, R), (0, 2, R), (3, 0, R), (4, 0, R)],
        );
        g.modules[4].test = true;
        let cfg = config("[rules.coupling]\ngod-fan-in = 2\ngod-fan-out = 2");
        assert!(run(&Structure, &g, &cfg).is_empty());
        g.modules[4].test = false;
        assert_eq!(run(&Structure, &g, &cfg).len(), 1);
    }

    #[test]
    fn hotspots_need_complexity_and_coupling() {
        let mut g = graph(
            &["busy", "simple", "x", "y"],
            &[(0, 2, R), (0, 3, R), (1, 2, R), (1, 3, R), (2, 1, R), (3, 1, R)],
        );
        g.modules[0].complexity = 30; // score 30 x 2
        g.modules[1].complexity = 5; // score 5 x 4, but too simple
        let cfg = config("[rules.hotspots]\nmax-score = 19\nmin-complexity = 10");
        let f = run(&Structure, &g, &cfg);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule_id, "hotspots");
        assert!(
            f[0].message.contains("complexity 30 x coupling 2 = 60"),
            "{}",
            f[0].message
        );
    }

    #[test]
    fn barrel_fan_out_counts_modules_seen_through() {
        let mut g = graph(&["app", "index", "a", "b", "c"], &[(0, 2, R), (0, 3, R), (0, 4, R)]);
        for e in &mut g.edges {
            e.via = vec![1];
        }
        let f = run(&Structure, &g, &config("[rules.barrel-fan-out]\nmax = 2"));
        assert_eq!(f.len(), 1);
        assert!(
            f[0].message.starts_with("`index` re-exports 3 modules"),
            "{}",
            f[0].message
        );
        assert_eq!(f[0].location.file.to_str(), Some("index.ts"));
    }

    #[test]
    fn unknown_options_are_errors() {
        let g = graph(&["a"], &[]);
        let cfg = config("[rules.coupling]\nmax-fanout = 2");
        let err = crate::testutil::try_run(&Structure, &g, &cfg).unwrap_err();
        assert!(format!("{err:#}").contains("unknown field `max-fanout`"), "{err:#}");
    }
}
