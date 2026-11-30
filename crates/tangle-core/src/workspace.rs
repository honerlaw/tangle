//! The workspace every rule checks: the project's files and config plus derived views of
//! them (the import graph today), each built on first use.

use crate::analyze::analyze;
use crate::config::Config;
use crate::language::Language;
use crate::model::Graph;
use crate::project::Project;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A project plus the derived views rules read. Rules that never ask for the import graph
/// never pay for it.
pub struct Workspace<'a> {
    project: Project,
    languages: Vec<&'a dyn Language>,
    graph: OnceLock<Graph>,
}

impl<'a> Workspace<'a> {
    pub fn new(project: Project, languages: Vec<&'a dyn Language>) -> Self {
        Workspace {
            project,
            languages,
            graph: OnceLock::new(),
        }
    }

    /// A workspace whose graph is already built (tests and callers that analyzed already).
    pub fn with_graph(project: Project, graph: Graph) -> Self {
        let ws = Workspace::new(project, Vec::new());
        let _ = ws.graph.set(graph);
        ws
    }

    /// A workspace over an already-built graph and a config, with the graph's module paths as
    /// its files and nothing read from disk.
    pub fn for_graph(graph: Graph, config: Config) -> Result<Self> {
        let files = graph.modules.iter().map(|m| m.path.clone()).collect();
        Ok(Workspace::with_graph(Project::in_memory(config, files)?, graph))
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn config(&self) -> &Config {
        &self.project.config
    }

    pub fn root(&self) -> &Path {
        self.project.root()
    }

    /// Every tracked or untracked-but-not-ignored file, minus `exclude`, sorted.
    pub fn files(&self) -> &[PathBuf] {
        self.project.files()
    }

    /// The import graph, built by the language plugins the first time a rule asks for it.
    pub fn graph(&self) -> Result<&Graph> {
        if let Some(g) = self.graph.get() {
            return Ok(g);
        }
        let built = analyze(&self.project, &self.languages)?;
        Ok(self.graph.get_or_init(|| built))
    }

    /// The import graph if some rule already built it.
    pub fn built_graph(&self) -> Option<&Graph> {
        self.graph.get()
    }
}
