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
    /// How many identical findings (same fingerprint) are accepted.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: usize,
}

fn one() -> usize {
    1
}

fn is_one(n: &usize) -> bool {
    *n == 1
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
                count: 1,
            })
            .collect();
        findings.sort_by(|a, b| (&a.rule_id, &a.file, &a.fingerprint).cmp(&(&b.rule_id, &b.file, &b.fingerprint)));
        // `dedup_by` passes (later, earlier): fold duplicates into the first entry's count.
        findings.dedup_by(|later, first| {
            let same = later.fingerprint == first.fingerprint;
            if same {
                first.count += 1;
                if let (Some(a), Some(b)) = (first.metric, later.metric) {
                    first.metric = Some(a.max(b));
                }
            }
            same
        });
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
    /// does) the entries sharing a member. Strongly connected components are maximal, so a
    /// cycle that overlaps a baselined one is that cycle, changed: it stays baselined while it
    /// does not grow (lost or renamed members) or weakens (runtime → type-only), is worsened
    /// once it grows or fuses two baselined cycles, and is new when it strengthens
    /// (type-only → runtime).
    pub fn status(&self, finding: &Finding) -> (Status, Vec<usize>) {
        if let Some(i) = self.findings.iter().position(|e| e.fingerprint == finding.fingerprint) {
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
        let kind = strength(&finding.rule_id);
        let overlapping: Vec<usize> = self
            .findings
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let comparable = match (kind, strength(&e.rule_id)) {
                    // Cycle kinds: an entry of the same or a stronger kind covers this finding.
                    (Some(now), Some(then)) => then >= now,
                    _ => e.rule_id == finding.rule_id,
                };
                comparable && e.members.iter().any(|m| current.contains(m.as_str()))
            })
            .map(|(i, _)| i)
            .collect();
        match overlapping.as_slice() {
            [] => (Status::New, Vec::new()),
            [i] => {
                let known: BTreeSet<&str> = self.findings[*i].members.iter().map(String::as_str).collect();
                // Worsened only when the cycle got bigger: a same-size change of members is
                // a rename (or one module swapped for another), not growth.
                if current.len() <= known.len() {
                    (Status::Baselined, overlapping)
                } else {
                    let gained: Vec<&str> = current.difference(&known).copied().collect();
                    let shown: Vec<&str> = gained.iter().take(5).copied().collect();
                    let more = if gained.len() > 5 {
                        format!(" and {} more", gained.len() - 5)
                    } else {
                        String::new()
                    };
                    (
                        Status::Worsened(format!(
                            "grew from {} to {} modules since the baseline: now includes {}{more}",
                            known.len(),
                            current.len(),
                            shown.join(", ")
                        )),
                        overlapping,
                    )
                }
            }
            many => (
                Status::Worsened(format!("merges {} cycles accepted by the baseline", many.len())),
                overlapping,
            ),
        }
    }

    pub fn compare(&self, findings: Vec<Finding>) -> Comparison {
        let mut matched = vec![false; self.findings.len()];
        // Identical findings (same fingerprint) are accepted up to the baselined count.
        let mut remaining: Vec<usize> = self.findings.iter().map(|e| e.count).collect();
        let mut out = Comparison::default();
        for mut f in findings {
            let (mut status, hits) = self.status(&f);
            if let [i] = hits.as_slice()
                && self.findings[*i].fingerprint == f.fingerprint
            {
                if remaining[*i] == 0 {
                    status = Status::New;
                } else {
                    remaining[*i] -= 1;
                }
            }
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
        // A baselined cycle whose modules are all inside a reported finding (a type-only cycle
        // absorbed into a grown deferred one) is not fixed, just reported under that finding.
        for (i, e) in self.findings.iter().enumerate() {
            if !matched[i] && !e.members.is_empty() {
                matched[i] = out
                    .reported
                    .iter()
                    .any(|f| e.members.iter().all(|m| f.members.contains(m)));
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

/// Cycle rules, strongest first: a cycle that only changes kind is the same cycle.
const CYCLE_RULES: [&str; 3] = ["cycle-runtime", "cycle-deferred", "cycle-type-only"];

fn strength(rule_id: &str) -> Option<usize> {
    CYCLE_RULES
        .iter()
        .position(|r| *r == rule_id)
        .map(|p| CYCLE_RULES.len() - p)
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
            rule_id: rule.into(),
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
            Status::Worsened(why) if why == "grew from 3 to 4 modules since the baseline: now includes d"
        ));
        // A runtime cycle that becomes type-only (an `import type` fix) is still accepted...
        assert_eq!(
            b.status(&finding("cycle-type-only", "k4", 3.0, &["a", "b", "c"])).0,
            Status::Baselined
        );
        let cmp = b.compare(vec![finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"])]);
        assert_eq!((cmp.reported.len(), cmp.baselined, cmp.fixed.len()), (0, 1, 1));
        assert_eq!(cmp.fixed[0].fingerprint, "c1");
        // ...as one inside a bigger reported finding is not fixed.
        let cmp = b.compare(vec![
            finding("coupling", "c1", 50.0, &[]),
            finding("cycle-type-only", "k5", 4.0, &["a", "b", "c", "d"]),
        ]);
        assert_eq!((cmp.reported.len(), cmp.baselined, cmp.fixed.len()), (1, 1, 0));
    }

    #[test]
    fn kind_changes_merges_and_duplicates() {
        let b = Baseline::from_findings(&[
            finding("cycle-type-only", "t1", 2.0, &["a", "b"]),
            finding("cycle-runtime", "r1", 2.0, &["c", "d"]),
            finding("cycle-runtime", "r2", 2.0, &["e", "f"]),
            finding("unresolved-import", "u1", 0.0, &[]),
            finding("unresolved-import", "u1", 0.0, &[]),
        ]);
        assert_eq!(b.findings.iter().find(|e| e.fingerprint == "u1").unwrap().count, 2);
        // A renamed member (same size) is the same cycle.
        assert_eq!(
            b.status(&finding("cycle-runtime", "r7", 2.0, &["c", "d2"])).0,
            Status::Baselined
        );
        // type-only → runtime: the cycle got stronger, so it is new.
        assert_eq!(
            b.status(&finding("cycle-runtime", "r9", 2.0, &["a", "b"])).0,
            Status::New
        );
        // Two baselined cycles fused by a new edge: worsened, though no module is new.
        assert_eq!(
            b.status(&finding("cycle-runtime", "r8", 4.0, &["c", "d", "e", "f"])).0,
            Status::Worsened("merges 2 cycles accepted by the baseline".into())
        );
        // A third identical unresolved import is reported.
        let cmp = b.compare(vec![
            finding("unresolved-import", "u1", 0.0, &[]),
            finding("unresolved-import", "u1", 0.0, &[]),
            finding("unresolved-import", "u1", 0.0, &[]),
        ]);
        assert_eq!((cmp.reported.len(), cmp.baselined), (1, 2));
        // A fixed runtime cycle inside a still-baselined (not reported) type-only one is fixed.
        let b = Baseline::from_findings(&[
            finding("cycle-runtime", "r1", 2.0, &["a", "b"]),
            finding("cycle-type-only", "t1", 4.0, &["a", "b", "c", "d"]),
        ]);
        let cmp = b.compare(vec![finding("cycle-type-only", "t1", 4.0, &["a", "b", "c", "d"])]);
        assert_eq!(cmp.fixed.len(), 1);
        assert_eq!(cmp.fixed[0].fingerprint, "r1");
    }
}
