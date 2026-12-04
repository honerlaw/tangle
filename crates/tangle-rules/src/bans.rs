//! `banned-edges`: forbidden imports, direct or through any chain of imports.
//!
//! A ban selects importing modules (`from`, `from-modules`, minus `except`) and either the
//! targets they may not reach (`to`, `to-modules`, `to-external`) or, as an allow-list, the
//! only targets they may import (`only`, `only-modules`, `only-external`).

use crate::chains::{Chains, Hop, locate};
use crate::select::{ExtPattern, IgnoreEdge, Sel, mask, names_hit};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use tangle_core::{EdgeKind, Finding, Graph, ModuleId, Rule, RuleContext, RuleInfo, Severity, Workspace, fingerprint};

pub const BANNED_EDGES: RuleInfo = RuleInfo {
    id: "banned-edges",
    summary: "Import forbidden by a [rules.banned-edges] ban",
    default_severity: Severity::Error,
    options: &["bans"],
};

const ID: &str = BANNED_EDGES.id;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Ban {
    /// Importing modules by path glob. With `from-modules` empty too: every module.
    #[serde(default)]
    pub from: Vec<String>,
    /// Importing modules by name, each with its descendants (`a.b` covers `a.b.c`).
    #[serde(default)]
    pub from_modules: Vec<String>,
    /// Importing modules exempt from this ban (path globs).
    #[serde(default)]
    pub except: Vec<String>,
    /// Forbidden project modules by path glob.
    #[serde(default)]
    pub to: Vec<String>,
    /// Forbidden project modules by name, each with its descendants.
    #[serde(default)]
    pub to_modules: Vec<String>,
    /// Forbidden external specifiers: `pkg` exactly, `pkg/**` the package and its subpaths.
    #[serde(default)]
    pub to_external: Vec<String>,
    /// Allow-list: the project modules `from` may import (besides itself). Present (even
    /// empty) makes this an allow-list ban.
    #[serde(default)]
    pub only: Option<Vec<String>>,
    #[serde(default)]
    pub only_modules: Vec<String>,
    #[serde(default)]
    pub only_external: Vec<String>,
    /// Only imports of these names count (`default` for a default import). Taking the whole
    /// module always counts. Direct bans only.
    #[serde(default)]
    pub names: Vec<String>,
    /// Exact imports to skip, `importer -> imported`, with import-linter's wildcards.
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Whether a chain through other modules counts. Defaults to true, as import-linter's
    /// `forbidden` contracts; ESLint-style bans set it to false.
    #[serde(default)]
    pub indirect: Option<bool>,
    /// Ignore type-only imports (they create no runtime dependency).
    #[serde(default)]
    pub allow_type_only: bool,
    /// Ignore deferred imports (`import()`, a `require` or `import` inside a function). ESLint's
    /// `no-restricted-imports` sees only static imports, so a port of one sets this.
    #[serde(default)]
    pub allow_deferred: bool,
    /// Shown in the finding.
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BanOptions {
    pub bans: Vec<Ban>,
}

/// A ban with its patterns compiled and checked against the graph.
struct Compiled<'b> {
    ban: &'b Ban,
    from: Vec<Sel>,
    sources: Vec<bool>,
    to: Vec<Sel>,
    to_external: Vec<ExtPattern>,
    allowed: Option<(Vec<bool>, Vec<ExtPattern>)>,
    ignore: Vec<IgnoreEdge>,
    indirect: bool,
}

impl Compiled<'_> {
    fn reason(&self) -> String {
        self.ban.reason.as_deref().map(|r| format!(": {r}")).unwrap_or_default()
    }

    fn kind_counts(&self, kind: EdgeKind) -> bool {
        match kind {
            EdgeKind::Runtime => true,
            EdgeKind::Deferred => !self.ban.allow_deferred,
            EdgeKind::TypeOnly => !self.ban.allow_type_only,
        }
    }

    fn ignored_edge(&self, graph: &Graph, from: ModuleId, to: ModuleId) -> bool {
        self.ignore
            .iter()
            .any(|ig| ig.matches_edge(&graph.modules[from], &graph.modules[to]))
    }

    fn ignored_external(&self, graph: &Graph, from: ModuleId, specifier: &str) -> bool {
        self.ignore
            .iter()
            .any(|ig| ig.matches_external(&graph.modules[from], specifier))
    }
}

fn compile<'b>(graph: &Graph, ban: &'b Ban) -> anyhow::Result<Compiled<'b>> {
    let allow_list = ban.only.is_some() || !ban.only_modules.is_empty() || !ban.only_external.is_empty();
    let deny_list = !ban.to.is_empty() || !ban.to_modules.is_empty() || !ban.to_external.is_empty();
    if allow_list == deny_list {
        anyhow::bail!(
            "[rules.{ID}]: each ban needs either targets (`to`, `to-modules`, `to-external`) or an allow-list (`only`, `only-modules`, `only-external`), not both"
        );
    }
    if allow_list && ban.indirect == Some(true) {
        anyhow::bail!("[rules.{ID}]: an allow-list ban (`only`) checks direct imports; remove `indirect = true`");
    }
    if !ban.names.is_empty() && (allow_list || ban.indirect != Some(false)) {
        anyhow::bail!("[rules.{ID}]: `names` applies to direct imports of listed targets; set `indirect = false`");
    }
    let from = Sel::list(ID, &ban.from, &ban.from_modules)?;
    let mut sources = if from.is_empty() {
        vec![true; graph.modules.len()]
    } else {
        mask(ID, graph, &from)?
    };
    // An exemption that matches nothing exempts nothing, so it is not held to a floor.
    for e in Sel::list(ID, &ban.except, &[])? {
        for m in graph.modules.iter().filter(|m| e.matches(m)) {
            sources[m.id] = false;
        }
    }
    let to = Sel::list(ID, &ban.to, &ban.to_modules)?;
    for t in &to {
        t.members(ID, graph)?;
    }
    let to_external = ban
        .to_external
        .iter()
        .map(|p| ExtPattern::parse(ID, p))
        .collect::<anyhow::Result<_>>()?;
    let allowed = if allow_list {
        let only = Sel::list(ID, ban.only.as_deref().unwrap_or(&[]), &ban.only_modules)?;
        let mut allowed = mask(ID, graph, &only)?;
        for (a, s) in allowed.iter_mut().zip(&sources) {
            *a |= *s;
        }
        let ext = ban
            .only_external
            .iter()
            .map(|p| ExtPattern::parse(ID, p))
            .collect::<anyhow::Result<_>>()?;
        Some((allowed, ext))
    } else {
        None
    };
    let ignore: Vec<IgnoreEdge> = ban
        .ignore
        .iter()
        .map(|t| IgnoreEdge::parse(ID, t))
        .collect::<anyhow::Result<_>>()?;
    // Every ignore must name an import that exists, as import-linter requires: a stale one
    // is an error rather than a silent no-op.
    for ig in &ignore {
        let used = graph
            .edges
            .iter()
            .any(|e| ig.matches_edge(&graph.modules[e.from], &graph.modules[e.to]))
            || graph
                .external_imports
                .iter()
                .any(|i| ig.matches_external(&graph.modules[i.from], &i.specifier));
        if !used {
            anyhow::bail!("[rules.{ID}]: ignore `{}` matches no import", ig.text);
        }
    }
    Ok(Compiled {
        ban,
        from,
        sources,
        to,
        to_external,
        allowed,
        ignore,
        indirect: deny_list && ban.indirect.unwrap_or(true),
    })
}

fn path(graph: &Graph, id: ModuleId) -> String {
    graph.modules[id].path.to_string_lossy().replace('\\', "/")
}

fn finding(severity: Severity, message: String, location: tangle_core::Site, key: &[String]) -> Finding {
    Finding {
        rule_id: ID.into(),
        severity,
        message,
        location,
        related: Vec::new(),
        fingerprint: fingerprint(ID, key),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

/// Every (importer, imported) pair with the edges that make it, strongest kind first. An
/// import seen through a re-export facade imports the facade too, so a barrel cannot launder
/// a banned dependency.
fn pairs(graph: &Graph) -> BTreeMap<(ModuleId, ModuleId), Vec<usize>> {
    let mut pairs: BTreeMap<(ModuleId, ModuleId), Vec<usize>> = BTreeMap::new();
    for (i, e) in graph.edges.iter().enumerate() {
        for target in e.via.iter().copied().chain([e.to]) {
            if e.from != target {
                pairs.entry((e.from, target)).or_default().push(i);
            }
        }
    }
    for edges in pairs.values_mut() {
        edges.sort_by_key(|i| graph.edges[*i].kind);
    }
    pairs
}

/// Direct imports: one finding per importing module and target.
fn direct(graph: &Graph, c: &Compiled<'_>, severity: Severity, out: &mut Vec<Finding>) {
    let target_mask: Vec<bool> = match &c.allowed {
        Some((allowed, _)) => allowed.iter().map(|a| !a).collect(),
        None => (0..graph.modules.len())
            .map(|id| c.to.iter().any(|t| t.matches(&graph.modules[id])))
            .collect(),
    };
    for ((from, to), edges) in pairs(graph) {
        if !c.sources[from] || !target_mask[to] {
            continue;
        }
        let Some(edge) = edges
            .iter()
            .map(|i| &graph.edges[*i])
            .find(|e| c.kind_counts(e.kind) && names_hit(&c.ban.names, &e.names) && !c.ignored_edge(graph, from, to))
        else {
            continue;
        };
        let (f, t) = (&graph.modules[from].name, &graph.modules[to].name);
        let message = match &c.allowed {
            Some(_) => format!("`{f}` may not import `{t}`, outside what the ban allows{}", c.reason()),
            None => format!("`{f}` may not import `{t}`{}", c.reason()),
        };
        out.push(finding(
            severity,
            message,
            edge.sites[0].clone(),
            &[format!("{}->{}", path(graph, from), path(graph, to))],
        ));
    }
    let mut seen = BTreeSet::new();
    for imp in &graph.external_imports {
        if !c.sources[imp.from] || !c.kind_counts(imp.kind) || !names_hit(&c.ban.names, &imp.names) {
            continue;
        }
        let banned = match &c.allowed {
            Some((_, ext)) => !imp.resolved || !ext.iter().any(|p| p.matches(graph, imp)),
            None => c.to_external.iter().any(|p| p.matches(graph, imp)),
        };
        if !banned || c.ignored_external(graph, imp.from, &imp.specifier) {
            continue;
        }
        if !seen.insert((imp.from, imp.specifier.clone())) {
            continue;
        }
        let f = &graph.modules[imp.from].name;
        let what = match c.ban.names.iter().find(|n| imp.names.contains(n)) {
            Some(name) => format!("`{name}` from `{}`", imp.specifier),
            None => format!("`{}`", imp.specifier),
        };
        let message = match (&c.allowed, imp.resolved) {
            (Some(_), false) => format!(
                "`{f}` imports `{}`, which cannot be resolved, and the ban allows only listed imports{}",
                imp.specifier,
                c.reason()
            ),
            (Some(_), true) => format!("`{f}` may not import {what}, outside what the ban allows{}", c.reason()),
            (None, _) => format!("`{f}` may not import {what}{}", c.reason()),
        };
        out.push(finding(
            severity,
            message,
            imp.site.clone(),
            &[format!("{}->{}", path(graph, imp.from), imp.specifier)],
        ));
    }
}

/// Chains: per importing entry and target entry, the shortest chain, with every importing
/// module that has one as the finding's members.
fn indirect(graph: &Graph, c: &Compiled<'_>, severity: Severity, out: &mut Vec<Finding>) -> anyhow::Result<()> {
    let chains = Chains::new(graph, |i| {
        let e = &graph.edges[i];
        c.kind_counts(e.kind) && !c.ignored_edge(graph, e.from, e.to)
    });
    let all = [None];
    let from_entries: Vec<Option<&Sel>> = if c.from.is_empty() {
        all.to_vec()
    } else {
        c.from.iter().map(Some).collect()
    };
    for fe in from_entries {
        let sources: Vec<ModuleId> = (0..graph.modules.len())
            .filter(|id| c.sources[*id] && fe.is_none_or(|s| s.matches(&graph.modules[*id])))
            .collect();
        let from_label = fe.map_or("every module", |s| s.label());
        for te in &c.to {
            let targets: Vec<ModuleId> = te
                .members(ID, graph)?
                .into_iter()
                .filter(|id| !sources.contains(id))
                .collect();
            let is_target = |m: ModuleId| targets.contains(&m);
            let Some((_, edges)) = chains.shortest(&sources, is_target) else {
                continue;
            };
            let hops: Vec<Hop> = edges.into_iter().map(Hop::Edge).collect();
            let reach = chains.reaching(&targets);
            report(
                graph,
                c,
                severity,
                (from_label, te.label()),
                &hops,
                (&sources, &reach),
                out,
            );
        }
        for te in &c.to_external {
            // Modules holding a counted import of this external target.
            let mut holders: BTreeMap<ModuleId, &tangle_core::ExternalImport> = BTreeMap::new();
            for imp in &graph.external_imports {
                if c.kind_counts(imp.kind)
                    && te.matches(graph, imp)
                    && !c.ignored_external(graph, imp.from, &imp.specifier)
                {
                    holders.entry(imp.from).or_insert(imp);
                }
            }
            let Some((holder, edges)) = chains.shortest(&sources, |m| holders.contains_key(&m)) else {
                continue;
            };
            let imp = holders[&holder];
            let mut hops: Vec<Hop> = edges.into_iter().map(Hop::Edge).collect();
            hops.push(Hop::External {
                from: holder,
                specifier: imp.specifier.clone(),
                site: imp.site.clone(),
            });
            let reach = chains.reaching(&holders.keys().copied().collect::<Vec<_>>());
            report(
                graph,
                c,
                severity,
                (from_label, te.label()),
                &hops,
                (&sources, &reach),
                out,
            );
        }
    }
    Ok(())
}

/// One finding for a banned chain: `labels` are the ban's (from, to) sides, `reached` the
/// source modules and which of them reach the target.
fn report(
    graph: &Graph,
    c: &Compiled<'_>,
    severity: Severity,
    (from_label, to_label): (&str, &str),
    hops: &[Hop],
    (sources, reach): (&[ModuleId], &[bool]),
    out: &mut Vec<Finding>,
) {
    let (location, related, chain) = locate(graph, hops);
    let members: Vec<String> = sources
        .iter()
        .filter(|s| reach[**s])
        .map(|s| graph.modules[*s].name.clone())
        .collect();
    let how = if hops.len() == 1 {
        format!("({chain})")
    } else {
        format!("(through {chain})")
    };
    let mut f = finding(
        severity,
        format!("`{from_label}` may not import `{to_label}`{} {how}", c.reason()),
        location,
        &[format!("chain:{from_label}->{to_label}")],
    );
    f.related = related;
    f.metric = Some(members.len() as f64);
    f.members = members;
    out.push(f);
}

/// The `banned-edges` rule.
pub struct Bans;

impl Rule for Bans {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![BANNED_EDGES]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = ctx.severity(&BANNED_EDGES) else {
            return Ok(Vec::new());
        };
        let opts: BanOptions = ctx.options(ID)?;
        if opts.bans.is_empty() {
            return Ok(Vec::new());
        }
        let graph = ws.graph()?;
        let mut out = Vec::new();
        for ban in &opts.bans {
            let c = compile(graph, ban)?;
            if c.indirect {
                indirect(graph, &c, severity, &mut out)?;
            } else {
                direct(graph, &c, severity, &mut out);
            }
        }
        // One finding per import: the first ban that applies reports it.
        let mut seen = BTreeSet::new();
        out.retain(|f| seen.insert(f.fingerprint.clone()));
        Ok(out)
    }
}

#[cfg(test)]
#[path = "bans_tests.rs"]
mod tests;
