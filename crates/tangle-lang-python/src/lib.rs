//! Python language plugin for tangle.
//!
//! Modules are `.py` files (and `.pyi` stubs without a matching `.py`) under source roots.
//! Default roots are the project root, every directory holding a `pyproject.toml`,
//! `setup.py` or `setup.cfg`, and the `src/` directory beside each of them; configure
//! them explicitly with `[languages.python] roots = ["services/api/src", ...]`.
//!
//! Edge kinds: imports under `if TYPE_CHECKING:` are type-only; imports inside a function
//! are deferred; everything else runs at import time.

mod extract;

use anyhow::Result;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use tangle_core::commands::mentions;
use tangle_core::{
    Conventions, FileFacts, Import, ImportSpec, Language, LanguageSession, LocalId, ModuleDecl, Outside, Project,
    Resolution,
};

pub struct PythonLanguage;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PythonConfig {
    /// Source roots, relative to the project root. Replaces the defaults when set.
    #[serde(default)]
    pub roots: Vec<PathBuf>,
}

/// Directories that hold installed or generated code rather than project sources.
/// (Virtual environments are recognized by their `pyvenv.cfg`, whatever they are named.)
const SKIP_DIRS: &[&str] = &["site-packages", "node_modules", "__pycache__", "__pypackages__"];

fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "py" || e == "pyi")
        && !path
            .components()
            .any(|c| c.as_os_str().to_str().is_some_and(|s| SKIP_DIRS.contains(&s)))
}

/// Every string in a TOML value that names a `.py` file.
fn python_files<'a>(value: &'a toml::Value, out: &mut Vec<&'a str>) {
    match value {
        toml::Value::String(s) if Path::new(s).extension().is_some_and(|e| e == "py") => out.push(s),
        toml::Value::Array(items) => items.iter().for_each(|v| python_files(v, out)),
        toml::Value::Table(t) => t.values().for_each(|v| python_files(v, out)),
        _ => {}
    }
}

/// Directories of virtual environments inside the project.
fn virtualenvs(project: &Project) -> Vec<PathBuf> {
    project
        .files()
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "pyvenv.cfg"))
        .filter_map(|f| f.parent().map(Path::to_path_buf))
        .collect()
}

/// The module word `i` of a command runs: `app` in `uvicorn app:main`, after `python -m`, or in
/// `from app import x`. A YAML key (`jobs:`), an image (`image: redis:alpine`) and another
/// command's `-m` are none.
fn module_word(words: &[String], i: usize) -> Option<&str> {
    let before = |n: usize| i.checked_sub(n).map_or("", |j| words[j].as_str());
    let word = words[i].as_str();
    if let Some((module, attribute)) = word.split_once(':') {
        let image = matches!(before(1), "image:" | "FROM" | "pull" | "push" | "run" | "-t" | "--tag");
        return (!image && module.split('.').all(is_identifier) && attribute.split('.').all(is_identifier))
            .then_some(module);
    }
    let python = || (2..=4).any(|n| before(n).contains("python"));
    let imported = || before(1) == "from" && words.get(i + 1).is_some_and(|w| w == "import");
    ((before(1) == "-m" && python()) || imported()).then_some(word)
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.all(|c| c.is_alphanumeric() || c == '_')
}

impl Language for PythonLanguage {
    fn name(&self) -> &'static str {
        "python"
    }

    fn detect(&self, project: &Project) -> bool {
        project.files().iter().any(|f| is_source(f))
    }

    fn discover(&self, project: &Project) -> Result<Box<dyn LanguageSession>> {
        let config: PythonConfig = project.config.language("python")?;
        Ok(Box::new(PySession::new(project, config)))
    }
}

struct PySession {
    modules: Vec<ModuleDecl>,
    /// Dotted name of each module, and the index of the root it was named from.
    dotted: Vec<(String, usize)>,
    /// Whether each module is a package (`__init__`).
    is_package: Vec<bool>,
    /// Dotted name → modules with that name (one per root that defines it).
    by_name: HashMap<String, Vec<LocalId>>,
    /// First components of every internal dotted name.
    top_level: HashSet<String>,
    /// Namespace packages (PEP 420: a directory of modules without `__init__.py`).
    namespaces: HashSet<String>,
}

fn default_roots(project: &Project) -> Vec<PathBuf> {
    let mut roots: BTreeSet<PathBuf> = BTreeSet::from([PathBuf::new()]);
    for f in project.files() {
        let Some(name) = f.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if matches!(name, "pyproject.toml" | "setup.py" | "setup.cfg") {
            let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
            roots.insert(dir.join("src"));
            roots.insert(dir);
        }
    }
    roots.into_iter().collect()
}

/// Dotted module name of `file` relative to `root`, if every component is an identifier.
fn dotted_name(root: &Path, file: &Path) -> Option<(String, bool)> {
    let rel = file.strip_prefix(root).ok()?;
    let mut parts: Vec<String> = rel
        .parent()
        .into_iter()
        .flat_map(|p| p.components())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let stem = rel.file_stem()?.to_string_lossy().into_owned();
    let package = stem == "__init__";
    if !package {
        parts.push(stem);
    }
    if parts.is_empty() || !parts.iter().all(|p| is_identifier(p)) {
        return None;
    }
    Some((parts.join("."), package))
}

impl PySession {
    fn new(project: &Project, config: PythonConfig) -> PySession {
        let roots: Vec<PathBuf> = if config.roots.is_empty() {
            default_roots(project)
        } else {
            // `./src` and `.` name the same directories as `src` and the root.
            config
                .roots
                .iter()
                .map(|r| {
                    r.components()
                        .filter(|c| !matches!(c, std::path::Component::CurDir))
                        .collect()
                })
                .collect()
        };
        let venvs = virtualenvs(project);
        let files: BTreeSet<&PathBuf> = project
            .files()
            .iter()
            .filter(|f| is_source(f) && !venvs.iter().any(|v| f.starts_with(v)))
            .collect();
        let mut session = PySession {
            modules: Vec::new(),
            dotted: Vec::new(),
            is_package: Vec::new(),
            by_name: HashMap::new(),
            top_level: HashSet::new(),
            namespaces: HashSet::new(),
        };
        for f in &files {
            // A stub shadows nothing when its implementation exists.
            if f.extension().is_some_and(|e| e == "pyi") && files.contains(&f.with_extension("py")) {
                continue;
            }
            // The deepest root that yields a valid dotted name wins (`src/pkg/a.py` → `pkg.a`).
            let named = roots
                .iter()
                .enumerate()
                .filter_map(|(i, r)| dotted_name(r, f).map(|(n, p)| (r.components().count(), i, n, p)))
                .max_by_key(|(depth, ..)| *depth);
            let id = session.modules.len();
            let (name, root, package) = match named {
                Some((_, i, n, p)) => (n, i, p),
                // Not importable from any root (e.g. a script in `my-tools/`): a node, never a target.
                None => (
                    f.with_extension("").to_string_lossy().replace('\\', "/"),
                    usize::MAX,
                    false,
                ),
            };
            if root != usize::MAX {
                session.by_name.entry(name.clone()).or_default().push(id);
                if let Some(first) = name.split('.').next() {
                    session.top_level.insert(first.to_string());
                }
            }
            session.modules.push(ModuleDecl {
                path: (*f).clone(),
                name: name.clone(),
                package: None,
            });
            session.dotted.push((name, root));
            session.is_package.push(package);
        }
        // Every proper prefix of a module name that is not itself a module is a namespace package.
        for (name, root) in &session.dotted {
            if *root == usize::MAX {
                continue;
            }
            let parts: Vec<&str> = name.split('.').collect();
            for n in 1..parts.len() {
                let prefix = parts[..n].join(".");
                if !session.by_name.contains_key(&prefix) {
                    session.namespaces.insert(prefix);
                }
            }
        }
        session
    }

    /// What command files run: `app/worker.py`, `-m pkg.worker`, `uvicorn pkg.main:app`,
    /// `-c "from pkg.build import build"`.
    fn commanded(&self, project: &Project, conventions: &Conventions) -> Vec<LocalId> {
        let by_path: HashMap<&Path, LocalId> = self
            .modules
            .iter()
            .enumerate()
            .map(|(i, m)| (m.path.as_path(), i))
            .collect();
        let mut out = Vec::new();
        for (file, words) in mentions(project) {
            let dir = file.parent().unwrap_or(Path::new(""));
            // A file from this one's directory, else the root, else the one package that has it.
            let at = |path: &str| {
                let path = path.trim_start_matches("./");
                let own = [dir, Path::new("")]
                    .into_iter()
                    .find_map(|d| by_path.get(d.join(path).as_path()));
                own.copied().or_else(|| {
                    let found: BTreeSet<LocalId> = conventions
                        .packages()
                        .filter_map(|p| by_path.get(p.join(path).as_path()).copied())
                        .collect();
                    (found.len() == 1).then(|| found.first().copied()).flatten()
                })
            };
            // A module of that name below this directory, else the only one.
            let named = |name: &str| {
                let all = self.by_name.get(name)?;
                let near = all.iter().find(|m| self.modules[**m].path.starts_with(dir));
                near.or(all.first().filter(|_| all.len() == 1)).copied()
            };
            for (i, word) in words.iter().enumerate() {
                let found = if Path::new(word).extension().is_some_and(|e| e == "py") {
                    // `/app/worker.py` is the image's path: the directory it copied to is not ours.
                    let word = word.trim_start_matches('/');
                    at(word).or_else(|| word.split_once('/').and_then(|(_, rest)| at(rest)))
                } else {
                    module_word(&words, i).and_then(named)
                };
                out.extend(found);
            }
        }
        out
    }

    /// The module named `name`, preferring one under the importer's own root.
    fn lookup(&self, name: &str, root: usize) -> Option<LocalId> {
        let candidates = self.by_name.get(name)?;
        candidates
            .iter()
            .copied()
            .find(|c| self.dotted[*c].1 == root)
            .or_else(|| candidates.first().copied())
    }
}

impl LanguageSession for PySession {
    fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    fn extract(&self, project: &Project, module: LocalId) -> Result<FileFacts> {
        let path = &self.modules[module].path;
        let source = project.read(path)?;
        Ok(extract::extract(&source, path.extension().is_some_and(|e| e == "pyi")))
    }

    /// `__main__.py` (`python -m pkg`), `conftest.py` (pytest loads it), and the modules
    /// `pyproject.toml` names as console scripts or entry points (`pkg.cli:main`), and those a Dockerfile, a workflow or a shell script runs.
    fn entries(&self, project: &Project, conventions: &Conventions) -> Outside {
        let mut out: Vec<LocalId> = (0..self.modules.len())
            .filter(|&m| {
                let name = self.modules[m].path.file_name().and_then(|n| n.to_str());
                matches!(name, Some("__main__.py" | "conftest.py"))
            })
            .collect();
        for f in project.files() {
            if f.file_name().is_none_or(|n| n != "pyproject.toml") {
                continue;
            }
            let Ok(text) = project.read(f) else { continue };
            let Ok(doc) = text.parse::<toml::Table>() else { continue };
            // A file a tool's table names (vulture's `paths = ["src", "whitelist.py"]`).
            let dir = f.parent().unwrap_or(Path::new(""));
            let mut named = Vec::new();
            doc.get("tool").into_iter().for_each(|t| python_files(t, &mut named));
            out.extend(named.iter().filter_map(|n| {
                let path = tangle_core::project::normalize(&dir.join(n));
                self.modules.iter().position(|m| m.path == path)
            }));
            let Some(proj) = doc.get("project").and_then(toml::Value::as_table) else {
                continue;
            };
            let mut tables: Vec<&toml::Table> = ["scripts", "gui-scripts"]
                .iter()
                .filter_map(|k| proj.get(*k).and_then(toml::Value::as_table))
                .collect();
            if let Some(groups) = proj.get("entry-points").and_then(toml::Value::as_table) {
                tables.extend(groups.values().filter_map(toml::Value::as_table));
            }
            for target in tables.iter().flat_map(|t| t.values()).filter_map(toml::Value::as_str) {
                let module = target.split(':').next().unwrap_or_default().trim();
                out.extend(self.by_name.get(module).into_iter().flatten());
            }
        }
        out.extend(self.commanded(project, conventions));
        Outside {
            entries: out,
            packages: Vec::new(),
        }
    }

    fn resolve(&self, from: LocalId, import: &Import) -> Resolution {
        let ImportSpec::Dotted { module, level, name } = &import.spec else {
            return Resolution::Ignore;
        };
        let (from_name, root) = &self.dotted[from];
        let base = if *level == 0 {
            module.clone()
        } else {
            if *root == usize::MAX {
                return Resolution::Unresolved("relative import in a file outside every source root".into());
            }
            // The importer's package: itself for `__init__`, else its parent.
            let mut parts: Vec<&str> = from_name.split('.').collect();
            if !self.is_package[from] {
                parts.pop();
            }
            for _ in 1..*level {
                if parts.pop().is_none() {
                    return Resolution::Unresolved("relative import beyond the top-level package".into());
                }
            }
            if parts.is_empty() {
                return Resolution::Unresolved(if *level > 1 {
                    "relative import beyond the top-level package".into()
                } else {
                    "relative import in a module that is not in a package".into()
                });
            }
            let mut full = parts.join(".");
            if !module.is_empty() {
                if !full.is_empty() {
                    full.push('.');
                }
                full.push_str(module);
            }
            full
        };
        let display = || {
            let dots = ".".repeat(*level as usize);
            format!("{dots}{module}")
        };
        if *level == 0
            && let Some(first) = base.split('.').next()
            && !self.top_level.contains(first)
        {
            return Resolution::External(first.to_string());
        }
        let internal = |module: LocalId, symbol: Option<String>| Resolution::Internal { module, symbol };
        match name.as_deref() {
            Some("*") | None => match self.lookup(&base, *root) {
                Some(m) => internal(m, None),
                // A namespace package has no file of its own to depend on.
                None if self.namespaces.contains(&base) => Resolution::Ignore,
                None => Resolution::Unresolved(format!("cannot resolve module `{}`", display())),
            },
            Some(n) => {
                let sub = if base.is_empty() {
                    n.to_string()
                } else {
                    format!("{base}.{n}")
                };
                if let Some(m) = self.lookup(&sub, *root) {
                    internal(m, None)
                } else if self.namespaces.contains(&sub) {
                    Resolution::Ignore
                } else if let Some(m) = self.lookup(&base, *root) {
                    internal(m, Some(n.to_string()))
                } else {
                    Resolution::Unresolved(format!("cannot resolve module `{}`", display()))
                }
            }
        }
    }
}
