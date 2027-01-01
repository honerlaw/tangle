//! The language-plugin interface.

use crate::conventions::Conventions;
use crate::model::{EdgeKind, Span};
use crate::project::Project;
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Index of a module within one language session (`0..session.modules().len()`).
pub type LocalId = usize;

/// A module discovered by a language plugin.
#[derive(Debug, Clone)]
pub struct ModuleDecl {
    /// File path relative to the project root.
    pub path: PathBuf,
    pub name: String,
    pub package: Option<String>,
}

/// How an import binds a name in the importing module, making it re-exportable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Binding {
    /// Binds a single name (`use a::Foo as Bar` binds `Bar`).
    Name(String),
    /// Binds every name of the target (`pub use a::*`, `export * from`).
    Glob,
}

/// One import statement (or one item of a grouped import).
#[derive(Debug, Clone)]
pub struct Import {
    /// Language-specific specifier, interpreted only by that language's `resolve`.
    pub spec: ImportSpec,
    pub kind: EdgeKind,
    pub span: Span,
    /// The name this import binds and re-exports to importers of this module, if any.
    /// Only bindings visible to other modules belong here.
    pub binding: Option<Binding>,
    /// Report a diagnostic if this import cannot be resolved. Speculative imports
    /// (e.g. Rust paths in expressions that may name a local item) set this to false.
    pub report_unresolved: bool,
    /// Only passes names on (`export { a } from './x'`, `export * from`): it makes them
    /// available to importers of this module without using them here.
    pub reexport: bool,
    /// Only runs the module (`import './polyfill'`): it loads the file but uses no export.
    pub side_effect: bool,
}

impl Import {
    /// Resolve `path` as an import would, for a file loaded by path (see [`FileFacts::loads`]).
    pub(crate) fn loading(path: &str) -> Import {
        Import {
            spec: ImportSpec::Specifier {
                specifier: path.to_string(),
                names: Vec::new(),
            },
            kind: EdgeKind::Runtime,
            span: Span::default(),
            binding: None,
            report_unresolved: false,
            reexport: false,
            side_effect: true,
        }
    }
}

/// The language-specific part of an import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSpec {
    /// Path segments plus the inline-module context they appear in (Rust).
    Path {
        segments: Vec<String>,
        context: Vec<String>,
    },
    /// A string specifier (`'./a'`, `'@app/x'`).
    Specifier { specifier: String, names: Vec<String> },
    /// A dotted module plus relative level and imported name (Python).
    Dotted {
        module: String,
        level: u32,
        name: Option<String>,
    },
}

/// A name a module exports from its own definitions (`export function a`, `export { b as c }`,
/// `export default`), not a re-export of another module's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportDecl {
    pub name: String,
    /// A type or interface: erased at runtime.
    pub type_only: bool,
    /// The exported name as written.
    pub span: Span,
    /// Type names its signature shows callers (a function's parameter and return types): when
    /// this export is used, those exported types are too.
    pub uses: Vec<String>,
}

/// Facts extracted from one module's source.
#[derive(Debug, Clone, Default)]
pub struct FileFacts {
    pub imports: Vec<Import>,
    /// Names this module defines itself (used to stop re-export following).
    pub defined: BTreeSet<String>,
    /// Names it exports from its own definitions (TypeScript/JavaScript only).
    pub exports: Vec<ExportDecl>,
    /// The source itself shows something but an import loads the file: a `#!` line, Python's
    /// `if __name__ == "__main__":`, TypeScript's `declare global`.
    pub entry: bool,
    /// Modules the source loads by path rather than by import, as written
    /// (`new URL('./worker.ts', import.meta.url)`): entries.
    pub loads: Vec<String>,
    /// Branch-and-nesting complexity of the file (`tangle_core::complexity`).
    pub complexity: u32,
}

/// What an import refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// A project module, optionally narrowed to a symbol it exports.
    Internal { module: LocalId, symbol: Option<String> },
    /// Several project modules that stand in for one, each on its own platform (`x.ios.ts` and
    /// `x.android.ts` for `./x`): the import reaches all of them.
    Variants {
        modules: Vec<LocalId>,
        symbol: Option<String>,
    },
    /// A dependency outside the project (`std`, `react`, `requests`).
    External(String),
    /// Could not be resolved; the string explains why.
    Unresolved(String),
    /// Not an import of a module at all (e.g. a path naming a local item).
    Ignore,
}

impl Resolution {
    /// The project modules the import reaches.
    #[must_use]
    pub fn modules(&self) -> &[LocalId] {
        match self {
            Resolution::Internal { module, .. } => std::slice::from_ref(module),
            Resolution::Variants { modules, .. } => modules,
            Resolution::External(_) | Resolution::Unresolved(_) | Resolution::Ignore => &[],
        }
    }
}

/// What files outside the import graph use (see [`LanguageSession::entries`]).
#[derive(Debug, Clone, Default)]
pub struct Outside {
    /// Modules something outside the graph runs or loads.
    pub entries: Vec<LocalId>,
    /// Packages a file that is not a module names, with that file.
    pub packages: Vec<(PathBuf, String)>,
}

/// A language plugin. Compiled into the binary and registered by the CLI.
pub trait Language: Send + Sync {
    /// Stable identifier, e.g. `rust`.
    fn name(&self) -> &'static str;
    /// Whether this language appears in the project.
    fn detect(&self, project: &Project) -> bool;
    /// Discover modules and prepare resolution state.
    fn discover(&self, project: &Project) -> Result<Box<dyn LanguageSession>>;
}

/// Per-project state for one language: its modules, facts and resolver.
pub trait LanguageSession: Send + Sync {
    fn modules(&self) -> &[ModuleDecl];
    /// Extract imports and definitions for one module. Called in parallel.
    fn extract(&self, project: &Project, module: LocalId) -> Result<FileFacts>;
    /// Resolve one import made by `from`.
    fn resolve(&self, from: LocalId, import: &Import) -> Resolution;
    /// Modules something outside the import graph runs or loads: a package's entry points,
    /// files its scripts name, every module of a Rust crate's `mod` tree, what a Dockerfile
    /// starts; and the packages such files name. Used only by the `unused` rules.
    fn entries(&self, _project: &Project, _conventions: &Conventions) -> Outside {
        Outside::default()
    }
}
