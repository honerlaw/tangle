//! Baselines: pending findings, held by a ratchet so they can only shrink.
//!
//! Each entry is a rule, a key (the finding's fingerprint) and a count (how many findings
//! share the key, or the sum of their quantities, such as copied tokens). Under the default
//! `exact` ratchet the live count must equal each entry: an unlisted key fails as new, a
//! higher count (or metric) as worsened, and a lower one as stale, so headroom never
//! accumulates. `tangle baseline --lower` only lowers or drops entries; growth takes a hand
//! edit, and a committed `[baseline.ceiling]` per rule must equal its entries' total, so it
//! takes two. The `lenient` ratchet reports new and worsened findings only.

use crate::config::Ratchet;
use crate::finding::{Finding, RuleInfo, fingerprint};
use crate::model::{Severity, Site, Span};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub const DEFAULT_FILE: &str = "tangle-baseline.json";
const VERSION: u32 = 2;

/// Findings about the baseline itself: stale entries and ceilings that differ from their total.
pub const RULE: RuleInfo = RuleInfo {
    id: "baseline",
    summary: "A baseline entry above what is measured, or a ceiling that differs from its entries' total",
    default_severity: Severity::Error,
    options: &[],
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    #[serde(rename = "rule", alias = "rule_id")]
    pub rule_id: String,
    #[serde(rename = "key", alias = "fingerprint")]
    pub fingerprint: String,
    /// How many findings share the key, or the sum of their quantities.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Kept for humans reviewing the baseline diff.
    pub file: String,
    pub message: String,
    /// Why the entry stays, written by hand; carried through `--lower` and rewrites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

fn one() -> u64 {
    1
}

fn is_one(n: &u64) -> bool {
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

/// An entry above what is measured: `measured` is what `--lower` writes in its place (`None`
/// when nothing is left of it).
#[derive(Debug, Clone)]
pub struct Stale {
    pub entry: Entry,
    pub measured: Option<Entry>,
}

/// The result of comparing findings with a baseline.
#[derive(Debug, Default)]
pub struct Comparison {
    /// Findings to report (new or worsened), with the worsening appended to the message.
    pub reported: Vec<Finding>,
    /// Number of findings the baseline accepts.
    pub baselined: usize,
    /// Lenient: entries no current finding matches (fixed, so the baseline can be refreshed).
    pub fixed: Vec<Entry>,
    /// Exact: entries above what is measured. Each one fails until `--lower` writes it down.
    pub stale: Vec<Stale>,
}

impl Comparison {
    /// The stale entries as `baseline` findings, located at the file each entry names.
    pub fn stale_findings(&self) -> Vec<Finding> {
        self.stale
            .iter()
            .map(|s| {
                let e = &s.entry;
                let now = match &s.measured {
                    None => "nothing is measured now".to_string(),
                    Some(m) if m.fingerprint != e.fingerprint => format!("it changed to: {}", m.message),
                    Some(m) => format!("{} is measured now", amount(m)),
                };
                baseline_finding(
                    PathBuf::from(&e.file),
                    format!(
                        "baseline stale: it holds `{}` at {} ({}), but {now}; run `tangle baseline --lower`",
                        e.rule_id,
                        amount(e),
                        e.message
                    ),
                    &format!("stale:{}", e.fingerprint),
                )
            })
            .collect()
    }
}

fn amount(e: &Entry) -> String {
    match e.metric {
        Some(m) if e.count == 1 => fmt(m),
        Some(m) => format!("{} (metric {})", e.count, fmt(m)),
        None => e.count.to_string(),
    }
}

fn baseline_finding(file: PathBuf, message: String, key: &str) -> Finding {
    Finding {
        rule_id: RULE.id.to_string(),
        severity: RULE.default_severity,
        message,
        location: Site {
            file,
            span: Span {
                start_line: 1,
                start_column: 1,
                end_line: 1,
                end_column: 1,
            },
        },
        related: Vec::new(),
        fingerprint: fingerprint(RULE.id, &[key.to_string()]),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

/// One entry per fingerprint, for the findings that share it.
fn entry_for(group: &[&Finding]) -> Entry {
    let f = group[0];
    Entry {
        rule_id: f.rule_id.clone(),
        fingerprint: f.fingerprint.clone(),
        count: group.iter().map(|f| f.amount()).sum(),
        metric: group.iter().filter_map(|f| f.metric).reduce(f64::max),
        members: f.members.clone(),
        file: f.location.file.to_string_lossy().replace('\\', "/"),
        message: f.message.clone(),
        reason: None,
    }
}

/// Findings grouped by fingerprint, in first-seen order.
fn groups(findings: &[Finding]) -> Vec<Vec<usize>> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        match index.get(f.fingerprint.as_str()) {
            Some(&g) => out[g].push(i),
            None => {
                index.insert(&f.fingerprint, out.len());
                out.push(vec![i]);
            }
        }
    }
    out
}

impl Baseline {
    pub fn from_findings(findings: &[Finding]) -> Self {
        let mut findings: Vec<Entry> = groups(findings)
            .iter()
            .map(|g| entry_for(&g.iter().map(|&i| &findings[i]).collect::<Vec<_>>()))
            .collect();
        findings.sort_by(|a, b| (&a.rule_id, &a.file, &a.fingerprint).cmp(&(&b.rule_id, &b.file, &b.fingerprint)));
        Baseline {
            version: VERSION,
            findings,
        }
    }

    /// Keep the hand-written reasons of `old` on the entries that still have its keys.
    pub fn with_reasons_from(mut self, old: &Baseline) -> Baseline {
        let reasons: HashMap<&str, &String> = old
            .findings
            .iter()
            .filter_map(|e| e.reason.as_ref().map(|r| (e.fingerprint.as_str(), r)))
            .collect();
        for e in &mut self.findings {
            if let Some(r) = reasons.get(e.fingerprint.as_str()) {
                e.reason = Some((*r).clone());
            }
        }
        self
    }

    /// Carry over the entries of `old` that `keep` names, since this run did not measure all of
    /// what they hold. Where both have a key, the larger holds everything seen.
    #[must_use]
    pub fn with_entries_from(mut self, old: &Baseline, keep: &dyn Fn(&str) -> bool) -> Baseline {
        for k in old.findings.iter().filter(|e| keep(&e.rule_id)) {
            match self.findings.iter_mut().find(|e| e.fingerprint == k.fingerprint) {
                Some(new) if new.count >= k.count => {}
                Some(new) => *new = k.clone(),
                None => self.findings.push(k.clone()),
            }
        }
        self.findings
            .sort_by(|a, b| (&a.rule_id, &a.file, &a.fingerprint).cmp(&(&b.rule_id, &b.file, &b.fingerprint)));
        self
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read baseline {}", path.display()))?;
        Baseline::parse(&text).with_context(|| format!("invalid baseline {}", path.display()))
    }

    /// Read a baseline, refusing a malformed one (an unknown version, an empty key, a zero
    /// count, a key listed twice) rather than reading it as something else.
    pub fn parse(text: &str) -> Result<Self> {
        let b: Baseline = serde_json::from_str(text)?;
        if b.version != VERSION && b.version != 1 {
            anyhow::bail!(
                "version {} is not {VERSION}; regenerate it with `tangle baseline`",
                b.version
            );
        }
        let mut seen = BTreeSet::new();
        for e in &b.findings {
            if e.fingerprint.is_empty() {
                anyhow::bail!("a `{}` entry has an empty key", e.rule_id);
            }
            if e.count == 0 {
                anyhow::bail!("`{}` entry {} has count 0", e.rule_id, e.fingerprint);
            }
            if !seen.insert(&e.fingerprint) {
                anyhow::bail!("key {} is listed twice", e.fingerprint);
            }
        }
        Ok(Baseline {
            version: VERSION,
            findings: b.findings,
        })
    }

    /// The baseline as written to disk.
    pub fn to_text(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_text()?).with_context(|| format!("cannot write baseline {}", path.display()))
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

    /// Compare findings with the baseline under a ratchet.
    pub fn compare(&self, findings: Vec<Finding>, ratchet: Ratchet) -> Comparison {
        match ratchet {
            Ratchet::Exact => self.compare_exact(findings),
            Ratchet::Lenient => self.compare_lenient(findings),
        }
    }

    fn compare_lenient(&self, findings: Vec<Finding>) -> Comparison {
        let mut matched = vec![false; self.findings.len()];
        // Identical findings (same fingerprint) are accepted up to the baselined count.
        let mut remaining: Vec<u64> = self.findings.iter().map(|e| e.count).collect();
        let mut out = Comparison::default();
        for mut f in findings {
            let (mut status, hits) = self.status(&f);
            if let [i] = hits.as_slice()
                && self.findings[*i].fingerprint == f.fingerprint
            {
                let a = f.amount();
                if remaining[*i] >= a {
                    remaining[*i] -= a;
                } else if f.quantity.is_some() {
                    let e = &self.findings[*i];
                    status = Status::Worsened(format!("grew from {} to {}", e.count, e.count - remaining[*i] + a));
                    remaining[*i] = 0;
                } else {
                    status = Status::New;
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

    /// Exact: every key's live count (and metric) must equal its entry.
    fn compare_exact(&self, findings: Vec<Finding>) -> Comparison {
        let by_key: HashMap<&str, usize> = self
            .findings
            .iter()
            .enumerate()
            .map(|(i, e)| (e.fingerprint.as_str(), i))
            .collect();
        let mut seen = vec![false; self.findings.len()];
        let mut out = Comparison::default();
        let mut report: Vec<(usize, Option<String>)> = Vec::new();
        let mut unmatched: Vec<Vec<usize>> = Vec::new();
        for group in groups(&findings) {
            let members: Vec<&Finding> = group.iter().map(|&i| &findings[i]).collect();
            let live = entry_for(&members);
            let Some(&i) = by_key.get(live.fingerprint.as_str()) else {
                unmatched.push(group);
                continue;
            };
            seen[i] = true;
            let e = &self.findings[i];
            let metric_up = matches!((e.metric, live.metric), (Some(a), Some(b)) if b > a);
            let metric_down = matches!((e.metric, live.metric), (Some(a), Some(b)) if b < a);
            if metric_up {
                let why = format!(
                    "worsened from {} to {}",
                    fmt(e.metric.unwrap_or(0.0)),
                    fmt(live.metric.unwrap_or(0.0))
                );
                report.extend(group.iter().map(|&j| (j, Some(why.clone()))));
            } else if live.count > e.count {
                if members.iter().any(|f| f.quantity.is_some()) {
                    let why = format!("grew from {} to {}", e.count, live.count);
                    report.extend(group.iter().map(|&j| (j, Some(why.clone()))));
                } else {
                    // Identical findings: the ones past the accepted count are new.
                    let accepted = e.count as usize;
                    out.baselined += accepted;
                    report.extend(group[accepted..].iter().map(|&j| (j, None)));
                }
            } else {
                out.baselined += group.len();
                if live.count < e.count || metric_down {
                    out.stale.push(Stale {
                        entry: e.clone(),
                        measured: Some(live),
                    });
                }
            }
        }
        // A finding with members whose key changed (a cycle that lost or swapped a module) is
        // the entry it overlaps, changed: stale when no bigger, so `--lower` re-keys it.
        for group in unmatched {
            let f = &findings[group[0]];
            let (status, hits) = if f.members.is_empty() {
                (Status::New, Vec::new())
            } else {
                self.status(f)
            };
            match (status, hits.as_slice()) {
                (Status::Baselined, [i]) if !seen[*i] => {
                    seen[*i] = true;
                    out.baselined += group.len();
                    let live = entry_for(&group.iter().map(|&j| &findings[j]).collect::<Vec<_>>());
                    out.stale.push(Stale {
                        entry: self.findings[*i].clone(),
                        measured: Some(live),
                    });
                }
                (Status::Worsened(why), _) => report.extend(group.iter().map(|&j| (j, Some(why.clone())))),
                _ => report.extend(group.iter().map(|&j| (j, None))),
            }
        }
        for (i, e) in self.findings.iter().enumerate() {
            if !seen[i] {
                out.stale.push(Stale {
                    entry: e.clone(),
                    measured: None,
                });
            }
        }
        report.sort_by_key(|(j, _)| *j);
        let mut why_of: HashMap<usize, Option<String>> = report.into_iter().collect();
        for (j, mut f) in findings.into_iter().enumerate() {
            if let Some(why) = why_of.remove(&j) {
                if let Some(why) = why {
                    f.message = format!("{} ({why})", f.message);
                }
                out.reported.push(f);
            }
        }
        out
    }

    /// The baseline after `--lower`: each stale entry replaced by what is measured, lowered
    /// (never above the entry) or dropped. Nothing is added and nothing is raised.
    pub fn lowered(&self, stale: &[Stale]) -> Baseline {
        let replace: HashMap<&str, &Stale> = stale.iter().map(|s| (s.entry.fingerprint.as_str(), s)).collect();
        let mut findings = Vec::new();
        for e in &self.findings {
            match replace.get(e.fingerprint.as_str()) {
                None => findings.push(e.clone()),
                Some(Stale { measured: None, .. }) => {}
                Some(Stale { measured: Some(m), .. }) => {
                    let mut low = m.clone();
                    low.reason = e.reason.clone();
                    low.count = low.count.min(e.count);
                    low.metric = match (e.metric, m.metric) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => b.or(a),
                    };
                    findings.push(low);
                }
            }
        }
        findings.sort_by(|a, b| (&a.rule_id, &a.file, &a.fingerprint).cmp(&(&b.rule_id, &b.file, &b.fingerprint)));
        Baseline {
            version: VERSION,
            findings,
        }
    }

    /// Each rule's entry total.
    pub fn totals(&self) -> BTreeMap<String, u64> {
        let mut t = BTreeMap::new();
        for e in &self.findings {
            *t.entry(e.rule_id.clone()).or_insert(0) += e.count;
        }
        t
    }

    /// `baseline` findings for every committed ceiling that differs from its rule's total.
    pub fn ceiling_findings(&self, ceilings: &BTreeMap<String, u64>, config_file: &Path) -> Vec<Finding> {
        let totals = self.totals();
        ceilings
            .iter()
            .filter_map(|(rule, &ceiling)| {
                let total = totals.get(rule).copied().unwrap_or(0);
                (total != ceiling).then(|| {
                    baseline_finding(
                        config_file.to_path_buf(),
                        format!(
                            "the baseline's `{rule}` entries total {total}, but [baseline.ceiling] says {ceiling}: set both in the same change"
                        ),
                        &format!("ceiling:{rule}"),
                    )
                })
            })
            .collect()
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
    use crate::config::Ratchet;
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
            quantity: None,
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
        let cmp = b.compare_lenient(vec![finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"])]);
        assert_eq!((cmp.reported.len(), cmp.baselined, cmp.fixed.len()), (0, 1, 1));
        assert_eq!(cmp.fixed[0].fingerprint, "c1");
        // ...as one inside a bigger reported finding is not fixed.
        let cmp = b.compare_lenient(vec![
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
        let cmp = b.compare_lenient(vec![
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
        let cmp = b.compare_lenient(vec![finding("cycle-type-only", "t1", 4.0, &["a", "b", "c", "d"])]);
        assert_eq!(cmp.fixed.len(), 1);
        assert_eq!(cmp.fixed[0].fingerprint, "r1");
    }

    #[test]
    fn exact_holds_counts_and_metrics_and_rekeys_a_shrunk_cycle() {
        let b = Baseline::from_findings(&[
            finding("coupling", "c1", 50.0, &[]),
            finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"]),
        ]);
        let exact = |fs: Vec<Finding>| b.compare(fs, Ratchet::Exact);
        // Equal: clean.
        let cmp = exact(vec![
            finding("coupling", "c1", 50.0, &[]),
            finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"]),
        ]);
        assert!(cmp.reported.is_empty() && cmp.stale.is_empty());
        // A lower metric is stale; a higher one is worsened.
        let cmp = exact(vec![
            finding("coupling", "c1", 49.0, &[]),
            finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"]),
        ]);
        assert_eq!((cmp.reported.len(), cmp.stale.len()), (0, 1));
        let cmp = exact(vec![
            finding("coupling", "c1", 51.0, &[]),
            finding("cycle-runtime", "k1", 3.0, &["a", "b", "c"]),
        ]);
        assert!(cmp.reported[0].message.ends_with("(worsened from 50 to 51)"));
        // A cycle that lost a member is the baselined one, stale; `--lower` re-keys it.
        let shrunk = finding("cycle-runtime", "k2", 2.0, &["a", "b"]);
        let cmp = exact(vec![finding("coupling", "c1", 50.0, &[]), shrunk]);
        assert_eq!((cmp.reported.len(), cmp.stale.len()), (0, 1));
        let lowered = b.lowered(&cmp.stale);
        assert!(
            lowered
                .findings
                .iter()
                .any(|e| e.fingerprint == "k2" && e.metric == Some(2.0))
        );
        assert!(!lowered.findings.iter().any(|e| e.fingerprint == "k1"));
    }
}
