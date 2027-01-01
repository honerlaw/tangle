//! Rule findings and the rule interface.

use crate::config::Config;
pub use crate::model::Severity;
use crate::model::Site;
use crate::workspace::Workspace;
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
    /// The rule id: a built-in rule's id, or a user-defined check's id.
    pub rule_id: String,
    pub severity: Severity,
    pub message: String,
    pub location: Site,
    pub related: Vec<RelatedLocation>,
    /// Stable identity for baselines: independent of line numbers and ordering.
    pub fingerprint: String,
    /// Size of the problem (cycle size, fan-out, score): a baselined finding whose metric
    /// grows is reported as worsened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<f64>,
    /// Modules that make up the finding (a cycle's component). A baselined finding is matched
    /// by overlap when its fingerprint changed, and is worsened when it gained members.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// What the baseline holds this finding's fingerprint to, summed over the findings that
    /// share it (copied tokens for a file pair). Unset counts each finding as 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<u64>,
}

impl Finding {
    /// This finding's share of its baseline entry's count.
    pub fn amount(&self) -> u64 {
        self.quantity.unwrap_or(1)
    }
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
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for b in &digest[..16] {
        out.push(HEX[usize::from(b >> 4)] as char);
        out.push(HEX[usize::from(b & 15)] as char);
    }
    out
}

/// Static description of one rule id.
#[derive(Debug, Clone, Copy)]
pub struct RuleInfo {
    pub id: &'static str,
    pub summary: &'static str,
    pub default_severity: Severity,
    /// The keys this rule accepts in `[rules.<id>]` besides `severity`.
    pub options: &'static [&'static str],
}

impl RuleInfo {
    /// Whether findings with `rule_id` belong to this rule. An id ending in `/` names a
    /// family whose checks are only known at run time (an outside tool's: `eslint/` covers
    /// `eslint/no-console`); any other id covers itself.
    pub fn covers(&self, rule_id: &str) -> bool {
        match self.id.strip_suffix('/') {
            Some(family) => rule_id
                .strip_prefix(family)
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|check| !check.is_empty()),
            None => self.id == rule_id,
        }
    }
}

/// Whether some rule in `infos` covers `rule_id`.
pub fn covered(infos: &[RuleInfo], rule_id: &str) -> bool {
    infos.iter().any(|i| i.covers(rule_id))
}

/// A rule plugin. One plugin may report under several rule ids.
pub trait Rule: Send + Sync {
    fn rules(&self) -> Vec<RuleInfo>;
    /// Produce findings. `severity` returns the configured severity per rule id
    /// (or `None` when disabled); rules must skip disabled ids. Rules read what they need
    /// from the workspace (files, config, the import graph), each view built on first use.
    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>>;

    /// What the run's summary says about how much of the rule ran.
    fn notes(&self) -> Vec<String> {
        Vec::new()
    }

    /// Tools this plugin considered and left out of the run, for the reason [`Rule::notes`] gives.
    /// `--only` takes their names, so that the reason is shown.
    fn left_out(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// Rule-id prefixes that `findings` (this run's) say were left unchecked, wholly or in part.
    /// An exemption or baseline entry under one is not judged by what this run measured.
    fn unjudged(&self, _findings: &[Finding]) -> Vec<String> {
        Vec::new()
    }
}

/// What a rule sees besides the graph.
pub struct RuleContext<'a> {
    pub config: &'a Config,
}

impl RuleContext<'_> {
    pub fn severity(&self, info: &RuleInfo) -> Option<Severity> {
        self.config.severity(info.id, info.default_severity)
    }

    /// The rule's own settings from `[rules.<id>]` (everything except `severity`).
    pub fn options<T: serde::de::DeserializeOwned + Default>(&self, rule_id: &str) -> anyhow::Result<T> {
        use anyhow::Context as _;
        match self.config.rules.get(rule_id) {
            Some(rule) if !rule.options.is_empty() => rule
                .options
                .clone()
                .try_into()
                .with_context(|| format!("invalid [rules.{rule_id}] config")),
            _ => Ok(T::default()),
        }
    }
}

/// Run every rule and return findings sorted by location then rule id.
pub fn run_rules(ws: &Workspace<'_>, rules: &[&dyn Rule]) -> anyhow::Result<Vec<Finding>> {
    let ctx = RuleContext { config: ws.config() };
    let mut findings: Vec<Finding> = Vec::new();
    for rule in rules {
        findings.extend(rule.check(ws, &ctx)?);
    }
    findings.sort_by(|a, b| {
        (&a.location.file, a.location.span, &a.rule_id).cmp(&(&b.location.file, b.location.span, &b.rule_id))
    });
    Ok(findings)
}
