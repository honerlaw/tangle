//! `cognitive-complexity`: no function's cognitive complexity exceeds `max` (default 15).
//!
//! The score is `eslint-plugin-sonarjs` 4.2.2's per function (see [`score`]), in TypeScript,
//! JavaScript, Python and Rust alike. The per-file `complexity` behind `hotspots` is a
//! different measure and does not change.
//!
//! A finding is fingerprinted by file and function name, never by line, and carries the score
//! as its metric: a baselined function that grows is worsened, one that shrinks leaves a stale
//! entry for `tangle baseline --lower`. Same-named functions in one file share an entry, held
//! to their count and their highest score.

mod score;

pub use score::{UnitScore, score};

use crate::lang::Lang;
use crate::select::{FileSet, opted_in};
use rayon::prelude::*;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tangle_core::{Finding, Rule, RuleContext, RuleInfo, Severity, Site, Workspace, fingerprint};

pub const COGNITIVE_COMPLEXITY: RuleInfo = RuleInfo {
    id: "cognitive-complexity",
    summary: "A function's cognitive complexity (sonarjs's per-function model) is above `max`",
    default_severity: Severity::Error,
    options: &["paths", "exclude", "max"],
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Options {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default = "fifteen")]
    max: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            paths: Vec::new(),
            exclude: Vec::new(),
            max: fifteen(),
        }
    }
}

/// sonarjs's and SonarQube's default threshold.
fn fifteen() -> u32 {
    15
}

pub struct CognitiveComplexity;

impl Rule for CognitiveComplexity {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![COGNITIVE_COMPLEXITY]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = opted_in(ctx, &COGNITIVE_COMPLEXITY) else {
            return Ok(Vec::new());
        };
        let o: Options = ctx.options(COGNITIVE_COMPLEXITY.id)?;
        let set = FileSet::new(&format!("[rules.{}]", COGNITIVE_COMPLEXITY.id), &o.paths, &o.exclude)?;
        let files: Vec<&PathBuf> = set.select(ws.files(), |f| Lang::for_path(f).is_some() && !is_declaration(f))?;
        let project = ws.project();
        let found: Vec<Vec<Finding>> = files
            .par_iter()
            .map(|rel| -> anyhow::Result<Vec<Finding>> {
                let lang = Lang::for_path(rel).expect("selected for a known language");
                let text = project.read(rel)?;
                let units = score(lang, &text).unwrap_or_default();
                Ok(units
                    .into_iter()
                    .filter(|u| u.score > o.max)
                    .map(|u| finding(rel, &u, o.max, severity))
                    .collect())
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(found.into_iter().flatten().collect())
    }
}

/// Declaration files hold no function bodies.
fn is_declaration(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    [".d.ts", ".d.mts", ".d.cts"].iter().any(|s| name.ends_with(s))
}

fn finding(rel: &Path, u: &UnitScore, max: u32, severity: Severity) -> Finding {
    let file = rel.to_string_lossy().replace('\\', "/");
    Finding {
        rule_id: COGNITIVE_COMPLEXITY.id.to_string(),
        severity,
        message: format!(
            "`{}` has cognitive complexity {} (max {max}): split it or flatten its branches",
            u.name, u.score
        ),
        location: Site {
            file: rel.to_path_buf(),
            span: u.span,
        },
        related: Vec::new(),
        fingerprint: fingerprint(COGNITIVE_COMPLEXITY.id, &[format!("{file}\n{}", u.name)]),
        metric: Some(f64::from(u.score)),
        members: Vec::new(),
        quantity: None,
    }
}

#[cfg(test)]
mod tests;
