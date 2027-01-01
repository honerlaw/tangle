//! tangle-core: the language-agnostic dependency graph, plugin interfaces and outputs.
//!
//! Language plugins implement [`Language`]; rule plugins implement [`Rule`].
//! A [`Workspace`] holds the project and builds derived views on demand (the import
//! [`Graph`], via [`analyze`]); [`run_rules`] turns it into [`Finding`]s, and [`output`]
//! renders them as text, SARIF or JSON.

pub mod analyze;
pub mod baseline;
pub mod commands;
pub mod complexity;
pub mod config;
pub mod conventions;
pub mod exempt;
pub mod finding;
pub mod frameworks;
pub mod language;
pub mod model;
pub mod npm;
pub mod output;
pub mod project;
pub mod reason;
mod reexports;
pub mod workspace;

pub use analyze::analyze;
pub use baseline::Baseline;
pub use complexity::complexity;
pub use config::Config;
pub use conventions::Conventions;
pub use finding::{Finding, RelatedLocation, Rule, RuleContext, RuleInfo, Severity, covered, fingerprint, run_rules};
pub use language::{
    Binding, ExportDecl, FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Outside,
    Resolution,
};
pub use model::{
    Diagnostic, Edge, EdgeKind, ExportBinding, ExternalImport, Graph, Module, ModuleId, Site, Span, WHOLE_MODULE,
};
pub use project::Project;
pub use workspace::Workspace;
