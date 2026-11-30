//! Module, external-specifier and edge selectors shared by the import-ban rules.

use globset::{Glob, GlobMatcher};
use tangle_core::{ExternalImport, Graph, Module, ModuleId};

/// Whether `name` is `module` or one of its descendants (`a.b` covers `a.b` and `a.b.c`, as
/// import-linter reads a module; `::` and `/` separate segments too).
pub fn covers(module: &str, name: &str) -> bool {
    match name.strip_prefix(module) {
        Some("") => true,
        Some(rest) => rest.starts_with('.') || rest.starts_with("::") || rest.starts_with('/'),
        None => false,
    }
}

/// One entry of a module list: a path glob, or a module name with its descendants.
pub struct Sel {
    label: String,
    glob: Option<GlobMatcher>,
}

impl Sel {
    pub fn glob(rule: &str, pattern: &str) -> anyhow::Result<Sel> {
        let glob = Glob::new(pattern)
            .map_err(|e| anyhow::anyhow!("invalid glob `{pattern}` in [rules.{rule}]: {e}"))?
            .compile_matcher();
        Ok(Sel {
            label: pattern.to_string(),
            glob: Some(glob),
        })
    }

    pub fn module(name: &str) -> Sel {
        Sel {
            label: name.to_string(),
            glob: None,
        }
    }

    /// Path globs then module names, in that order.
    pub fn list(rule: &str, globs: &[String], modules: &[String]) -> anyhow::Result<Vec<Sel>> {
        let mut out = Vec::with_capacity(globs.len() + modules.len());
        for g in globs {
            out.push(Sel::glob(rule, g)?);
        }
        out.extend(modules.iter().map(|m| Sel::module(m)));
        Ok(out)
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn matches(&self, m: &Module) -> bool {
        match &self.glob {
            Some(g) => g.is_match(&m.path),
            None => covers(&self.label, &m.name),
        }
    }

    /// The modules this entry selects; an entry that selects nothing is a configuration error
    /// (a typo or a deleted module would otherwise turn the rule off silently).
    pub fn members(&self, rule: &str, graph: &Graph) -> anyhow::Result<Vec<ModuleId>> {
        let ids: Vec<ModuleId> = graph.modules.iter().filter(|m| self.matches(m)).map(|m| m.id).collect();
        if ids.is_empty() {
            anyhow::bail!("[rules.{rule}]: `{}` matches no module", self.label);
        }
        Ok(ids)
    }
}

/// Mask of the modules any entry selects.
pub fn mask(rule: &str, graph: &Graph, sels: &[Sel]) -> anyhow::Result<Vec<bool>> {
    let mut out = vec![false; graph.modules.len()];
    for s in sels {
        for id in s.members(rule, graph)? {
            out[id] = true;
        }
    }
    Ok(out)
}

/// A specifier in `/`-separated form, so one pattern syntax serves every language
/// (`opensearchpy.helpers` and `serde::de` become `opensearchpy/helpers` and `serde/de`).
fn normalized(language: &str, specifier: &str) -> String {
    match language {
        "python" => specifier.replace('.', "/"),
        "rust" => specifier.replace("::", "/"),
        _ => specifier.to_string(),
    }
}

/// A `to-external` / `only-external` entry: `pkg` is that exact specifier, `pkg/**` is the
/// package and everything under it, and any other glob matches the whole specifier.
pub struct ExtPattern {
    label: String,
    kind: ExtKind,
}

enum ExtKind {
    Exact(String),
    Package(String),
    Glob(GlobMatcher),
}

impl ExtPattern {
    pub fn parse(rule: &str, entry: &str) -> anyhow::Result<ExtPattern> {
        let norm = entry.replace("::", "/");
        let kind = if let Some(pkg) = norm.strip_suffix("/**") {
            ExtKind::Package(pkg.to_string())
        } else if norm.contains(['*', '?', '[', '{']) {
            ExtKind::Glob(
                Glob::new(&norm)
                    .map_err(|e| anyhow::anyhow!("invalid pattern `{entry}` in [rules.{rule}]: {e}"))?
                    .compile_matcher(),
            )
        } else {
            ExtKind::Exact(norm)
        };
        Ok(ExtPattern {
            label: entry.to_string(),
            kind,
        })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn matches(&self, graph: &Graph, import: &ExternalImport) -> bool {
        let language = graph.modules[import.from].language;
        let spec = normalized(language, &import.specifier);
        let pattern = |p: &str| match language {
            "python" => p.replace('.', "/"),
            _ => p.to_string(),
        };
        match &self.kind {
            ExtKind::Exact(p) => spec == pattern(p),
            ExtKind::Package(p) => {
                let p = pattern(p);
                spec == p || spec.strip_prefix(&p).is_some_and(|r| r.starts_with('/'))
            }
            ExtKind::Glob(g) => g.is_match(&spec),
        }
    }
}

/// One side of an `ignore` edge: a dotted name with `*` (one segment) and `**` (one or more
/// segments) wildcards, as import-linter's `ignore_imports`, or a path glob when it has a `/`.
enum Side {
    Dotted(Vec<String>),
    Glob(GlobMatcher),
}

impl Side {
    fn parse(rule: &str, text: &str) -> anyhow::Result<Side> {
        if text.contains('/') {
            let g =
                Glob::new(text).map_err(|e| anyhow::anyhow!("invalid glob `{text}` in [rules.{rule}] ignore: {e}"))?;
            Ok(Side::Glob(g.compile_matcher()))
        } else {
            Ok(Side::Dotted(text.split('.').map(str::to_string).collect()))
        }
    }

    fn matches_name(&self, name: &str, path: Option<&std::path::Path>) -> bool {
        match self {
            Side::Glob(g) => g.is_match(
                path.map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.into()),
            ),
            Side::Dotted(segs) => {
                let parts: Vec<&str> = name.split(['.', ':']).filter(|s| !s.is_empty()).collect();
                segments_match(segs, &parts)
            }
        }
    }
}

fn segments_match(pattern: &[String], parts: &[&str]) -> bool {
    match pattern.split_first() {
        None => parts.is_empty(),
        Some((p, rest)) if p == "**" => (1..=parts.len()).any(|n| segments_match(rest, &parts[n..])),
        Some((p, rest)) => parts
            .split_first()
            .is_some_and(|(first, tail)| (p == "*" || p == first) && segments_match(rest, tail)),
    }
}

/// An `ignore` entry, `importer -> imported`. Every entry must match an import, as
/// import-linter requires: a stale ignore is an error, not a silent no-op.
pub struct IgnoreEdge {
    pub text: String,
    from: Side,
    to: Side,
}

impl IgnoreEdge {
    pub fn parse(rule: &str, text: &str) -> anyhow::Result<IgnoreEdge> {
        let Some((from, to)) = text.split_once("->") else {
            anyhow::bail!("[rules.{rule}] ignore `{text}` is not of the form `importer -> imported`");
        };
        Ok(IgnoreEdge {
            text: text.to_string(),
            from: Side::parse(rule, from.trim())?,
            to: Side::parse(rule, to.trim())?,
        })
    }

    pub fn matches_edge(&self, from: &Module, to: &Module) -> bool {
        self.from.matches_name(&from.name, Some(&from.path)) && self.to.matches_name(&to.name, Some(&to.path))
    }

    pub fn matches_external(&self, from: &Module, specifier: &str) -> bool {
        self.from.matches_name(&from.name, Some(&from.path)) && self.to.matches_name(specifier, None)
    }
}

/// Whether an import of `names` is caught by a `names` filter (empty: every import). Taking the
/// whole module (a namespace import, `export *`, `require`) is always caught.
pub fn names_hit(filter: &[String], names: &[String]) -> bool {
    filter.is_empty()
        || names
            .iter()
            .any(|n| n == tangle_core::WHOLE_MODULE || filter.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_descendants_only() {
        assert!(covers("a.b", "a.b"));
        assert!(covers("a.b", "a.b.c"));
        assert!(!covers("a.b", "a.bc"));
        assert!(covers("crate::x", "crate::x::y"));
    }

    #[test]
    fn dotted_wildcards() {
        let p = |s: &str| s.split('.').map(str::to_string).collect::<Vec<_>>();
        assert!(segments_match(&p("a.*.c"), &["a", "b", "c"]));
        assert!(!segments_match(&p("a.*.c"), &["a", "b", "x", "c"]));
        assert!(segments_match(&p("a.**.c"), &["a", "b", "x", "c"]));
        assert!(!segments_match(&p("a.**.c"), &["a", "c"]));
        assert!(segments_match(&p("a.**"), &["a", "b"]));
    }
}
