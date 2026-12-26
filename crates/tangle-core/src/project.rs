//! Project root, file listing and configuration.

use crate::config::{Config, UncitedSwitch};
use anyhow::{Context, Result};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};

/// A project being analyzed.
pub struct Project {
    root: PathBuf,
    pub config: Config,
    /// The config file that was loaded, if any (findings about the config point at it).
    config_file: Option<PathBuf>,
    files: Vec<PathBuf>,
    tests: GlobSet,
    uncited_switches: Vec<UncitedSwitch>,
}

impl Project {
    /// Open a project, loading `tangle.toml` from the root (or `config_path`).
    pub fn open(root: &Path, config_path: Option<&Path>) -> Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("cannot open project root {}", root.display()))?;
        let config_file = match config_path {
            Some(p) => Some(p.to_path_buf()),
            None => Some(root.join("tangle.toml")).filter(|p| p.is_file()),
        };
        let mut config = match &config_file {
            Some(p) => Config::load(p)?,
            None => Config::default(),
        };
        let uncited_switches = config.hold_switches(&root)?;
        let config_file = config_file.map(|p| {
            let abs = p.canonicalize().unwrap_or(p);
            abs.strip_prefix(&root).map(Path::to_path_buf).unwrap_or(abs)
        });
        let excludes = build_globset(&config.exclude)?;
        let tests = build_globset(&config.test_patterns())?;
        let mut files: Vec<PathBuf> = match git_files(&root) {
            Some(listed) => listed,
            None => walk_files(&root),
        };
        files.retain(|rel| !excludes.is_match(rel));
        files.sort();
        files.dedup();
        Ok(Project {
            root,
            config,
            config_file,
            files,
            tests,
            uncited_switches,
        })
    }

    /// A project that is never read from disk: rule tests over synthetic graphs.
    pub fn in_memory(config: Config, files: Vec<PathBuf>) -> Result<Self> {
        let tests = build_globset(&config.test_patterns())?;
        let mut files = files;
        files.sort();
        Ok(Project {
            root: PathBuf::from("."),
            config,
            config_file: None,
            files,
            tests,
            uncited_switches: Vec::new(),
        })
    }

    /// Whether `rel` is a test file (`tests` in `tangle.toml`).
    pub fn is_test(&self, rel: &Path) -> bool {
        self.tests.is_match(rel)
    }

    /// The severities below error that cite no record, and so do not apply.
    #[must_use]
    pub fn uncited_switches(&self) -> &[UncitedSwitch] {
        &self.uncited_switches
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The loaded config file, relative to the root when it lies under it.
    pub fn config_file(&self) -> Option<&Path> {
        self.config_file.as_deref()
    }

    /// All non-ignored, non-excluded files, relative to the root, sorted.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Whether `rel` is a listed (non-ignored, non-excluded) file.
    pub fn contains(&self, rel: &Path) -> bool {
        self.files.binary_search_by(|f| f.as_path().cmp(rel)).is_ok()
    }

    /// Read a project file as text; invalid UTF-8 is replaced rather than failing the run.
    pub fn read(&self, rel: &Path) -> Result<String> {
        let bytes = std::fs::read(self.root.join(rel)).with_context(|| format!("cannot read {}", rel.display()))?;
        Ok(match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        })
    }
}

/// The files git would show for `root`: tracked plus untracked-but-not-ignored, as git sees
/// them (`.gitignore`, `.git/info/exclude`, the global excludes file). `None` when `root` is
/// not in a git work tree, git is unavailable, or `root` itself is git-ignored (a scratch
/// copy under `target/`), so the walker takes over.
fn git_files(root: &Path) -> Option<Vec<PathBuf>> {
    let ignored = std::process::Command::new("git")
        .args(["check-ignore", "-q", "."])
        .current_dir(root)
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if ignored.success() {
        return None;
    }
    let out = std::process::Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .current_dir(root)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut files = Vec::new();
    for raw in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let rel = PathBuf::from(String::from_utf8_lossy(raw).into_owned());
        // A tracked file deleted in the work tree, or a submodule (a directory), is not a file.
        if root.join(&rel).is_file() {
            files.push(rel);
        }
    }
    Some(files)
}

/// Outside git: every file under `root` except `.git` and anything a `.gitignore` or
/// `.ignore` excludes. Hidden files count, as they do under git.
fn walk_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .follow_links(true)
        .filter_entry(|e| e.file_name() != ".git")
        .build();
    for entry in walker {
        // Unreadable entries (permissions, broken links, link loops) are skipped.
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .expect("walker yields paths under root")
            .to_path_buf();
        files.push(rel);
    }
    files
}

/// Normalize `a/./b/../c` to `a/c` without touching the filesystem.
#[must_use]
pub fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// A set of globs whose `*` stays inside one directory; one that does not compile matches nothing.
#[must_use]
pub fn globs(patterns: impl IntoIterator<Item = String>) -> GlobSet {
    let mut set = GlobSetBuilder::new();
    let one = |p: &String| GlobBuilder::new(p).literal_separator(true).build().ok();
    for glob in patterns.into_iter().filter_map(|p| one(&p)) {
        set.add(glob);
    }
    set.build().unwrap_or_default()
}

pub fn build_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for p in patterns {
        builder.add(Glob::new(p).with_context(|| format!("invalid glob {p:?} in tangle.toml"))?);
    }
    Ok(builder.build()?)
}
