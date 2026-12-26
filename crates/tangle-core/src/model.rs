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
    /// Names exported from the module's own definitions, each marked when some import reaches
    /// it after re-exports are followed. Internal to tangle: never serialized, so graph output
    /// and every finding stay as they were.
    #[serde(skip)]
    pub exports: Vec<ExportBinding>,
    /// Run or loaded from outside the import graph (see `LanguageSession::entries`). Internal
    /// to tangle, like `exports`.
    #[serde(skip)]
    pub entry: bool,
    /// The exports this module passes on (`export … from`, followed to the module that defines
    /// each): `(name passed on, defining module, name there)`. Internal to tangle, like
    /// `exports`.
    #[serde(skip)]
    pub reexports: Vec<(String, ModuleId, String)>,
}

/// One exported name of a module, and whether any import in the project reaches it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportBinding {
    pub name: String,
    pub type_only: bool,
    pub span: Span,
    /// An import names it (through any chain of re-exports), or takes its whole module.
    pub reached: bool,
    /// The file's exported types its signature names: used whenever it is.
    pub uses: Vec<String>,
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
    /// Names imported across the sites, as written at the import (before re-exports are
    /// followed); `*` when a site takes the whole module (namespace, glob, side effect,
    /// `require`, `import a.b`). Sorted, deduplicated.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
}

/// The name recorded when an import takes a whole module rather than named items.
pub const WHOLE_MODULE: &str = "*";

/// One import of something outside the project, or of something that could not be resolved.
#[derive(Debug, Clone, Serialize)]
pub struct ExternalImport {
    pub from: ModuleId,
    /// The full specifier as written: `lucide-react-native/icons`, `node:fs`,
    /// `opensearchpy.helpers`, `serde::Deserialize`.
    pub specifier: String,
    /// The top-level package the specifier resolves to (`lucide-react-native`, `fs`,
    /// `opensearchpy`), or the specifier itself when unresolved.
    pub package: String,
    /// Imported names, or [`WHOLE_MODULE`].
    pub names: Vec<String>,
    pub kind: EdgeKind,
    pub site: Site,
    /// False when the import could not be resolved at all (it is also in `unresolved`).
    pub resolved: bool,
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
    /// External (non-project) dependencies by importing module (top-level package names).
    pub externals: BTreeMap<ModuleId, BTreeSet<String>>,
    /// Every external or unresolved import, with its full specifier, in source order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub external_imports: Vec<ExternalImport>,
    /// Imports that could not be resolved.
    pub unresolved: Vec<Diagnostic>,
    /// Packages named by a file that is not a module (a tool config's string, a `.vue` import),
    /// with that file. Internal to tangle, like `Module::entry`.
    #[serde(skip)]
    pub outside_packages: Vec<(PathBuf, String)>,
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
