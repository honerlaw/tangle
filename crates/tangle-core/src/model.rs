//! The language-agnostic dependency graph model.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Note,
    Warning,
    Error,
}

/// Index of a module in [`Graph::modules`].
pub type ModuleId = usize;

/// How an import participates at runtime.
///
/// Ordered from strongest to weakest: a cycle is classified by the weakest
/// edge kind it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeKind {
    /// Loaded when the importing module is loaded.
    Runtime,
    /// Loaded lazily (function-local import, dynamic `import()`).
    Deferred,
    /// Erased at runtime (`import type`, `if TYPE_CHECKING:`).
    TypeOnly,
}

/// A 1-based source range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Default)]
pub struct Span {
    pub start_line: u32,
    pub start_column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl Span {
    /// Span with columns in UTF-16 code units (SARIF's default `columnKind`).
    pub fn from_node_in(node: &tree_sitter::Node<'_>, source: &[u8]) -> Self {
        let utf16_col = |byte: usize, col: usize| -> u32 {
            let line_start = byte - col;
            let prefix = String::from_utf8_lossy(&source[line_start..byte]);
            prefix.encode_utf16().count() as u32 + 1
        };
        let s = node.start_position();
        let e = node.end_position();
        Span {
            start_line: s.row as u32 + 1,
            start_column: utf16_col(node.start_byte(), s.column),
            end_line: e.row as u32 + 1,
            end_column: utf16_col(node.end_byte(), e.column),
        }
    }

    /// Span with byte columns (exact only for ASCII lines); prefer [`Span::from_node_in`].
    pub fn from_node(node: &tree_sitter::Node<'_>) -> Self {
        let s = node.start_position();
        let e = node.end_position();
        Span {
            start_line: s.row as u32 + 1,
            start_column: s.column as u32 + 1,
            end_line: e.row as u32 + 1,
            end_column: e.column as u32 + 1,
        }
    }
}

/// A location in a project file, path relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Site {
    pub file: PathBuf,
    pub span: Span,
}

/// A graph node: one source file.
#[derive(Debug, Clone, Serialize)]
pub struct Module {
    pub id: ModuleId,
    /// File path relative to the project root.
    pub path: PathBuf,
    /// Human-readable module name, e.g. `tangle_core::model` or `src/a.ts`.
    pub name: String,
    pub language: &'static str,
    /// Owning package / crate, when the language has one.
    pub package: Option<String>,
    /// Branch-and-nesting complexity of the whole file (see `tangle_core::complexity`).
    pub complexity: u32,
    /// A test file (`tests` in `tangle.toml`): its imports do not count toward fan-in.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
}

/// A dependency between two modules, merged across all import sites.
#[derive(Debug, Clone, Serialize)]
pub struct Edge {
    pub from: ModuleId,
    pub to: ModuleId,
    pub kind: EdgeKind,
    /// Import sites in `from` that produced this edge (sorted, deduplicated).
    pub sites: Vec<Site>,
    /// Re-exporting modules that were seen through to reach `to`.
    pub via: Vec<ModuleId>,
}

/// A problem tangle hit while building the graph (not a rule finding).
#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub site: Site,
    pub message: String,
}

/// The whole-project dependency graph.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Graph {
    pub modules: Vec<Module>,
    pub edges: Vec<Edge>,
    /// External (non-project) dependencies by importing module.
    pub externals: BTreeMap<ModuleId, BTreeSet<String>>,
    /// Imports that could not be resolved.
    pub unresolved: Vec<Diagnostic>,
}

impl Graph {
    /// Outgoing adjacency restricted to edges whose kind is at most `max_kind`.
    pub fn adjacency(&self, max_kind: EdgeKind) -> Vec<Vec<(ModuleId, usize)>> {
        let mut adj = vec![Vec::new(); self.modules.len()];
        for (idx, e) in self.edges.iter().enumerate() {
            if e.kind <= max_kind {
                adj[e.from].push((e.to, idx));
            }
        }
        for list in &mut adj {
            list.sort();
        }
        adj
    }
}
