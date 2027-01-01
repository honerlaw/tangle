//! Which of the projects a tsconfig `references` a file belongs to.

use std::path::{Path, PathBuf};
use tangle_core::Project;
use tangle_core::project::{globs, normalize};

fn list(json: &serde_json::Value, key: &str) -> Option<Vec<String>> {
    let items = json.get(key)?.as_array()?;
    Some(items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

/// Reads a tsconfig file as JSON.
type Read = fn(&Project, &Path) -> serde_json::Value;

/// One referenced project and the files it compiles.
pub struct Referenced {
    pub config: PathBuf,
    files: Vec<PathBuf>,
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

/// An `include` or `exclude` entry, matched below `base`.
struct Pattern {
    base: PathBuf,
    glob: globset::GlobSet,
}

impl Pattern {
    fn new(dir: &Path, text: &str) -> Pattern {
        let mut base = dir.to_path_buf();
        let mut rest = text.trim_end_matches('/');
        loop {
            if let Some(r) = rest.strip_prefix("./") {
                rest = r;
            } else if let Some(r) = rest.strip_prefix("../") {
                base.pop();
                rest = r;
            } else {
                break;
            }
        }
        // `src` names a file, or everything below a directory.
        let glob = match rest {
            "" | "." => globs(["**".to_string()]),
            rest => globs([rest.to_string(), format!("{rest}/**")]),
        };
        Pattern { base, glob }
    }

    fn matches(&self, file: &Path) -> bool {
        file.strip_prefix(&self.base).is_ok_and(|rel| self.glob.is_match(rel))
    }
}

impl Referenced {
    fn new(json: &serde_json::Value, config: PathBuf) -> Referenced {
        let dir = config.parent().unwrap_or(Path::new("")).to_path_buf();
        let patterns = |list: Vec<String>| list.iter().map(|p| Pattern::new(&dir, p)).collect();
        let files = list(json, "files");
        // Without `files` or `include`, everything below the config.
        let include = list(json, "include").or_else(|| files.is_none().then(|| vec![".".to_string()]));
        Referenced {
            files: files
                .unwrap_or_default()
                .iter()
                .map(|f| normalize(&dir.join(f)))
                .collect(),
            include: patterns(include.unwrap_or_default()),
            exclude: patterns(list(json, "exclude").unwrap_or_default()),
            config,
        }
    }

    pub fn has(&self, file: &Path) -> bool {
        let any = |patterns: &[Pattern]| patterns.iter().any(|p| p.matches(file));
        self.files.iter().any(|f| f == file) || any(&self.include) && !any(&self.exclude)
    }
}

/// The projects the tsconfig at `config` references, in order.
pub fn referenced(project: &Project, config: &Path, read: Read) -> Vec<Referenced> {
    let json = read(project, config);
    let dir = config.parent().unwrap_or(Path::new(""));
    let references = json.get("references").and_then(|r| r.as_array());
    references
        .into_iter()
        .flatten()
        .filter_map(|r| r.get("path")?.as_str())
        .map(|path| {
            let path = normalize(&dir.join(path));
            if path.extension().is_some_and(|e| e == "json") {
                path
            } else {
                path.join("tsconfig.json")
            }
        })
        .filter(|path| path != config && project.contains(path))
        .map(|path| Referenced::new(&read(project, &path), path))
        .collect()
}
