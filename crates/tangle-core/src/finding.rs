//! Rule findings and the rule interface.

use crate::config::Config;
pub use crate::model::Severity;
use crate::model::{Graph, Site};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// A secondary location attached to a finding.
#[derive(Debug, Clone, Serialize)]
pub struct RelatedLocation {
    pub site: Site,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub rule_id: &'static str,
    pub severity: Severity,
    pub message: String,
    pub location: Site,
    pub related: Vec<RelatedLocation>,
    /// Stable identity for baselines: independent of line numbers and ordering.
    pub fingerprint: String,
}

/// Compute a stable fingerprint from a rule id and identity parts (sorted first).
pub fn fingerprint(rule_id: &str, parts: &[String]) -> String {
    let mut sorted: Vec<&String> = parts.iter().collect();
    sorted.sort();
    let mut hasher = Sha256::new();
    hasher.update(rule_id.as_bytes());
    for p in sorted {
        hasher.update(b"\n");
        hasher.update(p.as_bytes());
    }
    let digest = hasher.finalize();
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Static description of one rule id.
#[derive(Debug, Clone, Copy)]
pub struct RuleInfo {
    pub id: &'static str,
    pub summary: &'static str,
    pub default_severity: Severity,
}

/// A rule plugin. One plugin may report under several rule ids.
pub trait Rule: Send + Sync {
    fn rules(&self) -> Vec<RuleInfo>;
    /// Produce findings. `severity` returns the configured severity per rule id
    /// (or `None` when disabled); rules must skip disabled ids.
    fn check(&self, graph: &Graph, ctx: &RuleContext<'_>) -> Vec<Finding>;
}

/// What a rule sees besides the graph.
pub struct RuleContext<'a> {
    pub config: &'a Config,
}

impl RuleContext<'_> {
    pub fn severity(&self, info: &RuleInfo) -> Option<Severity> {
        self.config.severity(info.id, info.default_severity)
    }
}

/// Run every rule and return findings sorted by location then rule id.
pub fn run_rules(graph: &Graph, config: &Config, rules: &[&dyn Rule]) -> Vec<Finding> {
    let ctx = RuleContext { config };
    let mut findings: Vec<Finding> = rules.iter().flat_map(|r| r.check(graph, &ctx)).collect();
    findings.sort_by(|a, b| {
        (&a.location.file, a.location.span, a.rule_id).cmp(&(&b.location.file, b.location.span, b.rule_id))
    });
    findings
}
