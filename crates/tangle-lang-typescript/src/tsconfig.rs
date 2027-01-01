//! The `tsconfig.json` compiler options that decide whether TypeScript elides imports.

use crate::package::package_name;
use crate::projects::{Referenced, referenced};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tangle_core::Project;
use tangle_core::project::normalize;

/// How a file's untagged imports are emitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Elision {
    /// Untagged imports are kept even when only used as types (`verbatimModuleSyntax`,
    /// `preserveValueImports`, `importsNotUsedAsValues: "preserve"`).
    pub preserve: bool,
    /// `emitDecoratorMetadata`: types named in decorated declarations are emitted as values.
    pub decorator_metadata: bool,
}

/// Strip `//` and `/* */` comments and trailing commas, which tsconfig files allow.
fn strip_jsonc(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\\' && i + 1 < bytes.len() {
                out.push_str(&text[i..i + 2]);
                i += 2;
                continue;
            }
            if c == b'"' {
                in_string = false;
            }
        } else if c == b'"' {
            in_string = true;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
            continue;
        } else if c == b',' {
            let rest = text[i + 1..].trim_start();
            if rest.starts_with('}') || rest.starts_with(']') {
                i += 1;
                continue;
            }
        }
        let len = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + len]);
        i += len;
    }
    out
}

/// A tsconfig as JSON; null when it cannot be read.
fn read(project: &Project, config: &Path) -> serde_json::Value {
    project
        .read(config)
        .ok()
        .and_then(|t| serde_json::from_str(&strip_jsonc(&t)).ok())
        .unwrap_or_default()
}

/// A tsconfig's module aliases: `paths` patterns (`@/*`) to targets (`./src/*`), resolved
/// against `base`, and a `baseUrl` that bare specifiers resolve under (paths relative to the
/// project root).
#[derive(Debug, Default)]
pub struct Paths {
    pub base: PathBuf,
    pub patterns: Patterns,
    pub base_url: Option<PathBuf>,
}

impl Paths {
    /// Candidate paths (relative to the root) for `spec`, best match first: an exact pattern,
    /// else the `*` pattern with the longest prefix, as TypeScript picks.
    pub fn candidates(&self, spec: &str) -> Vec<PathBuf> {
        let mut best: Option<(usize, &Vec<String>, &str)> = None;
        for (pattern, targets) in &self.patterns {
            if pattern == spec {
                best = Some((usize::MAX, targets, ""));
                break;
            }
            if let Some((prefix, suffix)) = pattern.split_once('*')
                && spec.len() >= prefix.len() + suffix.len()
                && let Some(star) = spec.strip_prefix(prefix).and_then(|r| r.strip_suffix(suffix))
                && best.is_none_or(|(len, _, _)| prefix.len() > len)
            {
                best = Some((prefix.len(), targets, star));
            }
        }
        let mut out: Vec<PathBuf> = best
            .map(|(_, targets, star)| {
                targets
                    .iter()
                    .map(|t| normalize(&self.base.join(t.replace('*', star))))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(base_url) = &self.base_url {
            out.push(normalize(&base_url.join(spec)));
        }
        out
    }
}

/// `paths` entries: a pattern and its targets.
type Patterns = Vec<(String, Vec<String>)>;

/// What tangle reads from one tsconfig (after `extends`).
#[derive(Debug, Clone, Default)]
struct Loaded {
    elision: Elision,
    /// Effective `baseUrl`, relative to the project root.
    base_url: Option<PathBuf>,
    /// Effective `paths` and the directory of the config that declared them.
    declared_paths: Option<(PathBuf, Arc<Patterns>)>,
    /// The aliases above, resolved after the whole `extends` chain is merged.
    paths: Option<Arc<Paths>>,
    /// `outDir` / `rootDir`, relative to the project root.
    out_dir: Option<PathBuf>,
    root_dir: Option<PathBuf>,
    /// `moduleSuffixes` (`.ios`, `.android`, the empty one), in order.
    suffixes: Option<Arc<Vec<String>>>,
    /// The nearest `tsconfig.json` itself.
    config: Option<PathBuf>,
}

/// `path` with `.json` added unless it has it (`tsconfig.base` → `tsconfig.base.json`).
fn with_json(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none_or(|e| e != "json") {
        path.as_mut_os_string().push(".json");
    }
    path
}

/// The `moduleSuffixes` these compiler options set.
fn suffixes(opts: &serde_json::Value) -> Option<Arc<Vec<String>>> {
    let list = opts.get("moduleSuffixes")?.as_array()?;
    Some(Arc::new(
        list.iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
    ))
}

/// Resolves the elision options for each directory from its nearest `tsconfig.json`.
pub struct Tsconfigs<'p> {
    project: &'p Project,
    /// Workspace package name → its directory.
    workspace: &'p BTreeMap<String, PathBuf>,
    by_file: HashMap<PathBuf, Loaded>,
    by_dir: HashMap<PathBuf, Loaded>,
    /// The projects each nearest tsconfig references.
    references: HashMap<PathBuf, Arc<Vec<Referenced>>>,
}

impl<'p> Tsconfigs<'p> {
    pub fn new(project: &'p Project, workspace: &'p BTreeMap<String, PathBuf>) -> Self {
        Tsconfigs {
            project,
            workspace,
            by_file: HashMap::new(),
            by_dir: HashMap::new(),
            references: HashMap::new(),
        }
    }

    /// Options for a source file in `dir` (relative to the root).
    pub fn for_dir(&mut self, dir: &Path) -> Elision {
        self.nearest(dir).elision
    }

    /// The `paths` that apply to a source file in `dir`, if its tsconfig declares any.
    pub fn paths_for_dir(&mut self, dir: &Path) -> Option<Arc<Paths>> {
        self.nearest(dir).paths
    }

    /// The `moduleSuffixes` that apply to `file`: its nearest tsconfig's, or those of the first
    /// project that tsconfig references which has the file.
    pub fn suffixes_for(&mut self, file: &Path) -> Option<Arc<Vec<String>>> {
        let nearest = self.nearest(file.parent().unwrap_or(Path::new("")));
        let Some(config) = nearest.config else {
            return nearest.suffixes;
        };
        let references = self
            .references
            .entry(config)
            .or_insert_with_key(|config| Arc::new(referenced(self.project, config, read)))
            .clone();
        match references.iter().find(|r| r.has(file)) {
            Some(r) => self.load(&r.config, 0).suffixes,
            None => nearest.suffixes,
        }
    }

    /// A base named through a workspace package, where TypeScript looks: the file
    /// (`@acme/tsconfig/native.json`, with or without `.json`), the directory's `tsconfig.json`,
    /// and for the package alone what its `package.json` names as `tsconfig`.
    fn workspace_base(&self, base: &str) -> Option<PathBuf> {
        let name = package_name(base);
        let dir = self.workspace.get(name)?;
        let sub = base[name.len()..].trim_start_matches('/');
        let named = || {
            let manifest = read(self.project, &dir.join("package.json"));
            Some(manifest.get("tsconfig")?.as_str()?.to_string())
        };
        let sub = if sub.is_empty() {
            named().unwrap_or_default()
        } else {
            sub.to_string()
        };
        let path = normalize(&dir.join(sub));
        [with_json(path.clone()), path.join("tsconfig.json")]
            .into_iter()
            .find(|p| self.project.contains(p))
    }

    fn nearest(&mut self, dir: &Path) -> Loaded {
        if let Some(l) = self.by_dir.get(dir) {
            return l.clone();
        }
        let config = dir.join("tsconfig.json");
        let loaded = if self.project.contains(&config) {
            let mut loaded = self.load(&config, 0);
            loaded.config = Some(config);
            loaded
        } else {
            match dir.parent() {
                Some(parent) => self.nearest(parent),
                None => Loaded::default(),
            }
        };
        self.by_dir.insert(dir.to_path_buf(), loaded.clone());
        loaded
    }

    /// Every `(outDir, rootDir)` pair declared by a tsconfig in the project, relative to the
    /// root: compiled output under `outDir` comes from the same path under `rootDir`. Without a
    /// `rootDir` the config's own directory and its `src/` are both candidates.
    pub fn output_layouts(&mut self) -> Vec<(PathBuf, PathBuf)> {
        let configs: Vec<PathBuf> = self
            .project
            .files()
            .iter()
            .filter(|f| {
                f.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("tsconfig") && n.ends_with(".json"))
                    && !f.components().any(|c| c.as_os_str() == "node_modules")
            })
            .cloned()
            .collect();
        let mut out = Vec::new();
        for config in configs {
            let loaded = self.load(&config, 0);
            let Some(out_dir) = loaded.out_dir else { continue };
            let dir = config.parent().unwrap_or(Path::new("")).to_path_buf();
            match loaded.root_dir {
                Some(root) => out.push((out_dir, root)),
                None => {
                    out.push((out_dir.clone(), dir.join("src")));
                    out.push((out_dir, dir));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// The options of the bases `json`, a tsconfig in `dir`, extends.
    fn inherited(&mut self, json: &serde_json::Value, dir: &Path, depth: usize) -> Loaded {
        let mut loaded = Loaded::default();
        let extends: Vec<String> = match json.get("extends") {
            Some(serde_json::Value::String(s)) => vec![s.clone()],
            Some(serde_json::Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            _ => Vec::new(),
        };
        for base in extends {
            // Only bases in the project can be read; package bases (`@tsconfig/node20`)
            // rarely set these options.
            let relative = base.starts_with('.');
            let path = if relative {
                Some(with_json(normalize(&dir.join(&base)))).filter(|p| self.project.contains(p))
            } else {
                self.workspace_base(&base)
            };
            let Some(path) = path else { continue };
            let inherited = self.load(&path, depth + 1);
            // A later base that does not set the suffixes keeps an earlier one's.
            let suffixes = inherited.suffixes.clone().or(loaded.suffixes.take());
            // A workspace package's base is read for its suffixes alone.
            if relative {
                loaded = inherited;
            }
            loaded.suffixes = suffixes;
        }
        loaded
    }

    fn load(&mut self, config: &Path, depth: usize) -> Loaded {
        if let Some(l) = self.by_file.get(config) {
            return l.clone();
        }
        let json = read(self.project, config);
        let dir = config.parent().unwrap_or(Path::new("")).to_path_buf();
        // Inherited first, then this file's own options override.
        let mut loaded = if depth < 8 {
            self.inherited(&json, &dir, depth)
        } else {
            Loaded::default()
        };
        if let Some(opts) = json.get("compilerOptions") {
            let flag = |name: &str| opts.get(name).and_then(|v| v.as_bool());
            if let Some(v) = flag("verbatimModuleSyntax").or(flag("preserveValueImports")) {
                loaded.elision.preserve = v;
            }
            if let Some(v) = opts.get("importsNotUsedAsValues").and_then(|v| v.as_str()) {
                loaded.elision.preserve = loaded.elision.preserve || v == "preserve";
            }
            if let Some(v) = flag("emitDecoratorMetadata") {
                loaded.elision.decorator_metadata = v;
            }
            loaded.suffixes = suffixes(opts).or(loaded.suffixes);
            // Paths are relative to the config that declares them.
            let path = |name: &str| opts.get(name).and_then(|v| v.as_str()).map(|p| normalize(&dir.join(p)));
            if let Some(p) = path("outDir") {
                loaded.out_dir = Some(p);
            }
            if let Some(p) = path("rootDir") {
                loaded.root_dir = Some(p);
            }
            if let Some(p) = path("baseUrl") {
                loaded.base_url = Some(p);
            }
            if let Some(serde_json::Value::Object(map)) = opts.get("paths") {
                let patterns = map
                    .iter()
                    .map(|(k, v)| {
                        let targets = match v {
                            serde_json::Value::Array(a) => {
                                a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()
                            }
                            serde_json::Value::String(t) => vec![t.clone()],
                            _ => Vec::new(),
                        };
                        (k.clone(), targets)
                    })
                    .collect();
                loaded.declared_paths = Some((dir.clone(), Arc::new(patterns)));
            }
        }
        // `paths` targets resolve against the effective `baseUrl` (a child's overrides an
        // inherited one), else against the config that declares them.
        loaded.paths = match (&loaded.declared_paths, &loaded.base_url) {
            (None, None) => None,
            (declared, base_url) => Some(Arc::new(Paths {
                base: base_url
                    .clone()
                    .or_else(|| declared.as_ref().map(|(d, _)| d.clone()))
                    .unwrap_or_default(),
                patterns: declared.as_ref().map(|(_, p)| p.as_ref().clone()).unwrap_or_default(),
                base_url: base_url.clone(),
            })),
        };
        self.by_file.insert(config.to_path_buf(), loaded.clone());
        loaded
    }
}

#[cfg(test)]
mod tests {
    use super::{Paths, strip_jsonc};

    #[test]
    fn paths_pick_exact_then_longest_prefix() {
        let p = Paths {
            base_url: None,
            base: "app".into(),
            patterns: vec![
                ("@/*".into(), vec!["./src/*".into(), "./gen/*".into()]),
                ("@/lib/*".into(), vec!["./lib/*".into()]),
                ("config".into(), vec!["./config/index.ts".into()]),
            ],
        };
        assert_eq!(
            p.candidates("@/a/b"),
            ["app/src/a/b", "app/gen/a/b"].map(std::path::PathBuf::from)
        );
        assert_eq!(p.candidates("@/lib/x"), ["app/lib/x"].map(std::path::PathBuf::from));
        assert_eq!(
            p.candidates("config"),
            ["app/config/index.ts"].map(std::path::PathBuf::from)
        );
        assert!(p.candidates("react").is_empty());
    }

    #[test]
    fn strips_comments_and_trailing_commas() {
        let text = "{\n  // a comment\n  \"a\": \"x // not a comment\", /* block */\n  \"b\": [1, 2,],\n}\n";
        let v: serde_json::Value = serde_json::from_str(&strip_jsonc(text)).unwrap();
        assert_eq!(v["a"], "x // not a comment");
        assert_eq!(v["b"].as_array().unwrap().len(), 2);
    }
}
