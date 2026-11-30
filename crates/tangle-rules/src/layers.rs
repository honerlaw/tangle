//! Declared architecture rules: `layers` and `banned-edges`.

use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::collections::BTreeMap;
use tangle_core::{EdgeKind, Finding, Graph, ModuleId, Rule, RuleContext, RuleInfo, Severity, Workspace, fingerprint};

pub const LAYERS: RuleInfo = RuleInfo {
    id: "layers",
    summary: "Import from a lower layer into a higher one (declared in [rules.layers])",
    default_severity: Severity::Error,
    options: &["layers", "allow-type-only"],
};
pub const BANNED_EDGES: RuleInfo = RuleInfo {
    id: "banned-edges",
    summary: "Import forbidden by a [rules.banned-edges] ban",
    default_severity: Severity::Error,
    options: &["bans"],
};

/// One layer: the modules whose paths match any of `paths`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub name: String,
    pub paths: Vec<String>,
}

/// `[rules.layers]`: layers listed from the top (e.g. `app`) to the bottom (e.g. `domain`).
/// A module may import its own layer and the layers listed after it.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct LayerOptions {
    pub layers: Vec<Layer>,
    /// Ignore type-only imports (they create no runtime dependency).
    pub allow_type_only: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ban {
    /// Importing modules (globs); every module when empty.
    #[serde(default)]
    pub from: Vec<String>,
    /// Imported modules (globs).
    pub to: Vec<String>,
    /// Shown in the finding.
    #[serde(default)]
    pub reason: Option<String>,
    /// Ignore type-only imports for this ban.
    #[serde(default, rename = "allow-type-only")]
    pub allow_type_only: bool,
}

/// `[rules.banned-edges]`: `bans = [{ from = [...], to = [...], reason = "..." }]`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BanOptions {
    pub bans: Vec<Ban>,
}

fn globs(rule: &str, patterns: &[String]) -> anyhow::Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(p).map_err(|e| anyhow::anyhow!("invalid glob `{p}` in [rules.{rule}]: {e}"))?);
    }
    Ok(b.build()?)
}

fn path(graph: &Graph, id: ModuleId) -> String {
    graph.modules[id].path.to_string_lossy().replace('\\', "/")
}

/// One finding per importing/imported pair, at its first import site. `violation` sees the
/// pair's strongest edge kind. An import seen through a re-export facade imports the facade
/// too (`ui/page` → `api/index` → `api/internal/secret` checks both), so a barrel cannot launder a
/// banned or layer-crossing dependency.
fn edge_findings(
    graph: &Graph,
    info: &RuleInfo,
    severity: Severity,
    mut violation: impl FnMut(ModuleId, ModuleId, EdgeKind) -> Option<String>,
) -> Vec<Finding> {
    let mut pairs: BTreeMap<(ModuleId, ModuleId), usize> = BTreeMap::new();
    for (i, e) in graph.edges.iter().enumerate() {
        for target in e.via.iter().copied().chain([e.to]) {
            if e.from == target {
                continue;
            }
            // The strongest edge for the pair decides (runtime beats type-only).
            let slot = pairs.entry((e.from, target)).or_insert(i);
            if e.kind < graph.edges[*slot].kind {
                *slot = i;
            }
        }
    }
    let mut out = Vec::new();
    for ((from, to), i) in pairs {
        let edge = &graph.edges[i];
        let Some(message) = violation(from, to, edge.kind) else {
            continue;
        };
        out.push(Finding {
            rule_id: info.id.into(),
            severity,
            message,
            location: edge.sites[0].clone(),
            related: Vec::new(),
            fingerprint: fingerprint(info.id, &[format!("{}->{}", path(graph, from), path(graph, to))]),
            metric: None,
            members: Vec::new(),
        });
    }
    out
}

/// The `layers` and `banned-edges` rules.
pub struct Architecture;

impl Rule for Architecture {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![LAYERS, BANNED_EDGES]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let graph = ws.graph()?;
        let mut out = Vec::new();
        if let Some(sev) = ctx.severity(&LAYERS) {
            let opts: LayerOptions = ctx.options(LAYERS.id)?;
            let sets = opts
                .layers
                .iter()
                .map(|l| globs(LAYERS.id, &l.paths))
                .collect::<anyhow::Result<Vec<_>>>()?;
            // First matching layer wins.
            let layer: Vec<Option<usize>> = graph
                .modules
                .iter()
                .map(|m| sets.iter().position(|s| s.is_match(&m.path)))
                .collect();
            out.extend(edge_findings(graph, &LAYERS, sev, |from, to, kind| {
                let (a, b) = (layer[from]?, layer[to]?);
                if b >= a || (kind == EdgeKind::TypeOnly && opts.allow_type_only) {
                    return None;
                }
                let (la, lb) = (&opts.layers[a].name, &opts.layers[b].name);
                Some(format!(
                    "`{}` (layer `{la}`) imports `{}` (layer `{lb}`): `{la}` is below `{lb}` and may not depend on it",
                    graph.modules[from].name, graph.modules[to].name
                ))
            }));
        }
        if let Some(sev) = ctx.severity(&BANNED_EDGES) {
            let opts: BanOptions = ctx.options(BANNED_EDGES.id)?;
            let bans = opts
                .bans
                .iter()
                .map(|b| Ok((globs(BANNED_EDGES.id, &b.from)?, globs(BANNED_EDGES.id, &b.to)?)))
                .collect::<anyhow::Result<Vec<_>>>()?;
            out.extend(edge_findings(graph, &BANNED_EDGES, sev, |from, to, kind| {
                let (f, t) = (&graph.modules[from].path, &graph.modules[to].path);
                // The first ban that applies to this edge.
                let ban = bans.iter().zip(&opts.bans).find_map(|((fs, ts), ban)| {
                    let applies = (fs.is_empty() || fs.is_match(f))
                        && ts.is_match(t)
                        && !(kind == EdgeKind::TypeOnly && ban.allow_type_only);
                    applies.then_some(ban)
                })?;
                let reason = ban.reason.as_deref().map(|r| format!(": {r}")).unwrap_or_default();
                Some(format!(
                    "`{}` may not import `{}`{reason}",
                    graph.modules[from].name, graph.modules[to].name
                ))
            }));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::Architecture;
    use crate::testutil::{config, graph, run};
    use tangle_core::EdgeKind::{Runtime as R, TypeOnly as T};

    const NAMES: &[&str] = &["ui/page", "ui/widget", "domain/order", "domain/user", "infra/db"];

    #[test]
    fn lower_layers_may_not_import_higher_ones() {
        // ui → domain is fine; domain → ui is not (runtime and type-only); infra is unlayered.
        let g = graph(
            NAMES,
            &[(0, 2, R), (2, 1, R), (3, 0, T), (2, 4, R), (4, 0, R), (0, 1, R)],
        );
        let layers = r#"[rules.layers]
layers = [{ name = "ui", paths = ["ui/**"] }, { name = "domain", paths = ["domain/**"] }]
"#;
        let f = run(&Architecture, &g, &config(layers));
        let msgs: Vec<&str> = f.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            msgs,
            [
                "`domain/order` (layer `domain`) imports `ui/widget` (layer `ui`): `domain` is below `ui` and may not depend on it",
                "`domain/user` (layer `domain`) imports `ui/page` (layer `ui`): `domain` is below `ui` and may not depend on it",
            ]
        );
        let f = run(&Architecture, &g, &config(&format!("{layers}allow-type-only = true\n")));
        assert_eq!(f.len(), 1);
        // No layers declared: nothing.
        assert!(run(&Architecture, &g, &Default::default()).is_empty());
    }

    #[test]
    fn bans() {
        let g = graph(NAMES, &[(0, 4, R), (2, 4, T), (3, 4, R), (1, 2, R)]);
        let cfg = config(
            r#"[rules.banned-edges]
bans = [
  { from = ["ui/**"], to = ["infra/**"], reason = "go through the domain" },
  { to = ["infra/db.ts"], allow-type-only = true },
]
"#,
        );
        let f = run(&Architecture, &g, &cfg);
        let msgs: Vec<&str> = f.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            msgs,
            [
                "`domain/user` may not import `infra/db`",
                "`ui/page` may not import `infra/db`: go through the domain",
            ]
        );
    }

    #[test]
    fn re_export_facades_do_not_launder_imports() {
        // ui/page imports `secret`, defined in infra/db, through the domain/order facade.
        let mut g = graph(NAMES, &[(0, 4, R)]);
        g.edges[0].via = vec![2];
        let cfg = config(
            r#"[rules.banned-edges]
bans = [{ from = ["ui/**"], to = ["domain/**"] }]

[rules.layers]
layers = [{ name = "domain", paths = ["domain/**"] }, { name = "ui", paths = ["ui/**"] }]
"#,
        );
        let f = run(&Architecture, &g, &cfg);
        let msgs: Vec<&str> = f.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            msgs,
            [
                "`ui/page` may not import `domain/order`",
                "`ui/page` (layer `ui`) imports `domain/order` (layer `domain`): `ui` is below `domain` and may not depend on it",
            ]
        );
    }

    #[test]
    fn invalid_globs_are_errors() {
        let g = graph(NAMES, &[]);
        let cfg = config("[rules.banned-edges]\nbans = [{ to = [\"a/[\"] }]");
        let err = crate::testutil::try_run(&Architecture, &g, &cfg).unwrap_err();
        assert!(format!("{err:#}").contains("invalid glob `a/[`"), "{err:#}");
    }
}
