//! `unresolved-import`: imports tangle could not resolve (enabled by `--strict`).

use tangle_core::{Finding, Rule, RuleContext, RuleInfo, Severity, Workspace, fingerprint};

pub const UNRESOLVED: RuleInfo = RuleInfo {
    id: "unresolved-import",
    summary: "An import that tangle could not resolve to a module",
    default_severity: Severity::Error,
    options: &[],
};

pub struct UnresolvedImports;

impl Rule for UnresolvedImports {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![UNRESOLVED]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let graph = ws.graph()?;
        let Some(severity) = ctx.severity(&UNRESOLVED) else {
            return Ok(Vec::new());
        };
        Ok(graph
            .unresolved
            .iter()
            .map(|d| Finding {
                rule_id: UNRESOLVED.id.into(),
                severity,
                message: d.message.clone(),
                location: d.site.clone(),
                related: Vec::new(),
                fingerprint: fingerprint(
                    UNRESOLVED.id,
                    &[d.site.file.to_string_lossy().into_owned(), d.message.clone()],
                ),
                metric: None,
                members: Vec::new(),
                quantity: None,
            })
            .collect())
    }
}
