//! Renderers: human text, SARIF 2.1.0 and JSON.

use crate::finding::{Finding, RuleInfo, Severity};
use crate::model::{Graph, Site};
use serde_json::{Value, json};
use std::fmt::Write as _;

fn display_path(site: &Site) -> String {
    site.file.to_string_lossy().replace('\\', "/")
}

/// Relative URI reference for SARIF: percent-encode everything except unreserved characters and `/`.
fn uri(site: &Site) -> String {
    let mut out = String::new();
    for b in display_path(site).bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn level(sev: Severity) -> &'static str {
    match sev {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

/// Human-readable report.
/// `graph` is the import graph when some rule built it; its size is then summarized.
pub fn text(graph: Option<&Graph>, findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let _ = writeln!(out, "{}[{}] {}", level(f.severity), f.rule_id, f.message);
        let _ = writeln!(
            out,
            "  --> {}:{}:{}",
            display_path(&f.location),
            f.location.span.start_line,
            f.location.span.start_column
        );
        for r in &f.related {
            let _ = writeln!(
                out,
                "      {}:{}:{} {}",
                display_path(&r.site),
                r.site.span.start_line,
                r.site.span.start_column,
                r.message
            );
        }
        out.push('\n');
    }
    let errors = findings.iter().filter(|f| f.severity == Severity::Error).count();
    match graph {
        Some(graph) => {
            let _ = writeln!(
                out,
                "tangle: {} modules, {} edges, {} findings ({} errors), {} unresolved imports",
                graph.modules.len(),
                graph.edges.len(),
                findings.len(),
                errors,
                graph.unresolved.len()
            );
        }
        None => {
            let _ = writeln!(out, "tangle: {} findings ({} errors)", findings.len(), errors);
        }
    }
    out
}

fn physical(site: &Site) -> Value {
    json!({
        "artifactLocation": { "uri": uri(site) },
        "region": {
            "startLine": site.span.start_line,
            "startColumn": site.span.start_column,
            "endLine": site.span.end_line,
            "endColumn": site.span.end_column,
        }
    })
}

/// SARIF 2.1.0 log with one run.
pub fn sarif(findings: &[Finding], rules: &[RuleInfo]) -> Value {
    let rule_index = |id: &str| rules.iter().position(|r| r.id == id);
    let results: Vec<Value> = findings
        .iter()
        .map(|f| {
            let related: Vec<Value> = f
                .related
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    json!({
                        "id": i,
                        "physicalLocation": physical(&r.site),
                        "message": { "text": r.message },
                    })
                })
                .collect();
            let mut result = json!({
                "ruleId": f.rule_id,
                "level": level(f.severity),
                "message": { "text": f.message },
                "locations": [{ "physicalLocation": physical(&f.location) }],
                "relatedLocations": related,
                "partialFingerprints": { "tangle/v1": f.fingerprint },
            });
            if let Some(idx) = rule_index(&f.rule_id) {
                result["ruleIndex"] = json!(idx);
            }
            result
        })
        .collect();
    let rule_defs: Vec<Value> = rules
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "shortDescription": { "text": r.summary },
                "defaultConfiguration": { "level": level(r.default_severity) },
            })
        })
        .collect();
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "tangle",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/honerlaw/tangle",
                    "rules": rule_defs,
                }
            },
            "results": results,
        }]
    })
}

/// Machine-readable dump of the graph and findings.
/// `graph` is `null` when no rule built it.
pub fn json(graph: Option<&Graph>, findings: &[Finding]) -> Value {
    json!({
        "graph": graph,
        "findings": findings,
    })
}
