//! Baselines: accept today's findings so `tangle check` only fails on new or worsened ones.

use crate::finding::Finding;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

pub const DEFAULT_FILE: &str = "tangle-baseline.json";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub rule_id: String,
    pub fingerprint: String,
    /// Kept for humans reviewing the baseline diff.
    pub file: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub version: u32,
    pub findings: Vec<Entry>,
}

/// How a current finding relates to the baseline.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Not in the baseline.
    New,
    /// In the baseline and no worse.
    Baselined,
    /// In the baseline but bigger: the reason is shown with the finding.
    Worsened(String),
}

/// The result of comparing findings with a baseline.
#[derive(Debug, Default)]
pub struct Comparison {
    /// Findings to report (new or worsened), with the worsening appended to the message.
    pub reported: Vec<Finding>,
    /// Number of findings suppressed because the baseline accepts them.
    pub baselined: usize,
    /// Baseline entries no current finding matches: fixed, so the baseline can be refreshed.
    pub fixed: Vec<Entry>,
}

impl Baseline {
    pub fn from_findings(findings: &[Finding]) -> Self {
        let mut findings: Vec<Entry> = findings
            .iter()
            .map(|f| Entry {
                rule_id: f.rule_id.to_string(),
                fingerprint: f.fingerprint.clone(),
                file: f.location.file.to_string_lossy().replace('\\', "/"),
                message: f.message.clone(),
                metric: f.metric,
                members: f.members.clone(),
            })
            .collect();
        findings.sort_by(|a, b| (&a.rule_id, &a.file, &a.fingerprint).cmp(&(&b.rule_id, &b.file, &b.fingerprint)));
        findings.dedup_by(|a, b| a.fingerprint == b.fingerprint);
        Baseline {
            version: VERSION,
            findings,
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read baseline {}", path.display()))?;
        let b: Baseline =
            serde_json::from_str(&text).with_context(|| format!("invalid baseline {}", path.display()))?;
        if b.version != VERSION {
            anyhow::bail!(
                "baseline {} has version {}, expected {VERSION}; regenerate it with `tangle baseline`",
                path.display(),
                b.version
            );
        }
        Ok(b)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        std::fs::write(path, text).with_context(|| format!("cannot write baseline {}", path.display()))
    }

    /// Classify one finding. A finding matches the entry with its fingerprint, else (for
    /// findings with members, such as cycles, whose fingerprint changes when the member set
    /// does) an entry of the same rule sharing a member. Strongly connected components are
    /// maximal, so a cycle that overlaps a baselined one is that cycle, changed: it is
    /// baselined while it only lost members, and worsened once it gains one.
    pub fn status(&self, finding: &Finding) -> (Status, Vec<usize>) {
        let by_fp = self.findings.iter().position(|e| e.fingerprint == finding.fingerprint);
        if let Some(i) = by_fp {
            let e = &self.findings[i];
            return match (e.metric, finding.metric) {
                (Some(old), Some(new)) if new > old => (
                    Status::Worsened(format!("worsened from {} to {}", fmt(old), fmt(new))),
                    vec![i],
                ),
                _ => (Status::Baselined, vec![i]),
            };
        }
        if finding.members.is_empty() {
            return (Status::New, Vec::new());
        }
        let current: BTreeSet<&str> = finding.members.iter().map(String::as_str).collect();
        let overlapping: Vec<usize> = self
            .findings
            .iter()
            .enumerate()
            .filter(|(_, e)| e.rule_id == finding.rule_id && e.members.iter().any(|m| current.contains(m.as_str())))
            .map(|(i, _)| i)
            .collect();
        if overlapping.is_empty() {
            return (Status::New, Vec::new());
        }
        let known: BTreeSet<&str> = overlapping
            .iter()
            .flat_map(|i| self.findings[*i].members.iter().map(String::as_str))
            .collect();
        let gained: Vec<&str> = current.difference(&known).copied().collect();
        if gained.is_empty() {
            (Status::Baselined, overlapping)
        } else {
            let shown: Vec<&str> = gained.iter().take(5).copied().collect();
            let more = if gained.len() > 5 {
                format!(" and {} more", gained.len() - 5)
            } else {
                String::new()
            };
            (
                Status::Worsened(format!(
                    "grew since the baseline: now includes {}{more}",
                    shown.join(", ")
                )),
                overlapping,
            )
        }
    }

    pub fn compare(&self, findings: Vec<Finding>) -> Comparison {
        let mut matched = vec![false; self.findings.len()];
        // A baselined cycle whose modules are now all inside a bigger finding (a type-only cycle
        // absorbed into a deferred one) is not fixed, just reported under another finding.
        let current: Vec<BTreeSet<String>> = findings
            .iter()
            .filter(|f| !f.members.is_empty())
            .map(|f| f.members.iter().cloned().collect())
            .collect();
        for (i, e) in self.findings.iter().enumerate() {
            matched[i] = !e.members.is_empty() && current.iter().any(|c| e.members.iter().all(|m| c.contains(m)));
        }
        let mut out = Comparison::default();
        for mut f in findings {
            let (status, hits) = self.status(&f);
            for i in hits {
                matched[i] = true;
            }
            match status {
                Status::Baselined => out.baselined += 1,
                Status::New => out.reported.push(f),
                Status::Worsened(why) => {
                    f.message = format!("{} ({why})", f.message);
                    out.reported.push(f);
                }
            }
        }
        out.fixed = self
            .findings
            .iter()
            .zip(matched)
            .filter(|(_, m)| !m)
            .map(|(e, _)| e.clone())
            .collect();
        out
    }
}

fn fmt(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::{Baseline, Status};
    use crate::finding::Finding;
    use crate::model::{Severity, Site};

    fn finding(rule: &'static str, fp: &str, metric: f64, members: &[&str]) -> Finding {
        Finding {
            rule_id: rule,
            severity: Severity::Error,
            message: "m".into(),
            location: Site {
                file: "a.ts".into(),
                span: Default::default(),
            },
            related: Vec::new(),
            fingerprint: fp.into(),
            metric: Some(metric),
            members: members.iter().map(|m| m.to_string()).collect(),
        }
    }

    #[test]
    fn metrics_and_members() {
        let b = Baseline::from_findings(&[
            finding("coupling", "c1", 50.0, &[]),
            finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"]),
        ]);
        assert_eq!(b.status(&finding("coupling", "c1", 50.0, &[])).0, Status::Baselined);
        assert_eq!(b.status(&finding("coupling", "c1", 49.0, &[])).0, Status::Baselined);
        assert_eq!(
            b.status(&finding("coupling", "c1", 51.0, &[])).0,
            Status::Worsened("worsened from 50 to 51".into())
        );
        assert_eq!(b.status(&finding("coupling", "c2", 1.0, &[])).0, Status::New);
        // A cycle that lost a member is still accepted; one that gained a member is worse.
        assert_eq!(
            b.status(&finding("cycle-runtime", "k2", 2.0, &["a", "b"])).0,
            Status::Baselined
        );
        assert!(matches!(
            b.status(&finding("cycle-runtime", "k3", 4.0, &["a", "b", "c", "d"])).0,
            Status::Worsened(why) if why == "grew since the baseline: now includes d"
        ));
        // Same modules under a stronger rule (type-only → runtime) is new.
        assert_eq!(
            b.status(&finding("cycle-type-only", "k4", 3.0, &["a", "b", "c"])).0,
            Status::New
        );
        let cmp = b.compare(vec![finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"])]);
        assert_eq!((cmp.reported.len(), cmp.baselined, cmp.fixed.len()), (0, 1, 1));
        assert_eq!(cmp.fixed[0].fingerprint, "c1");
        // The baselined runtime cycle absorbed into a bigger type-only finding is not fixed.
        let cmp = b.compare(vec![
            finding("coupling", "c1", 50.0, &[]),
            finding("cycle-type-only", "k5", 4.0, &["a", "b", "c", "d"]),
        ]);
        assert_eq!((cmp.reported.len(), cmp.baselined, cmp.fixed.len()), (1, 1, 0));
    }
}
