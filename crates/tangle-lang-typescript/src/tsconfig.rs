//! The `tsconfig.json` compiler options that decide whether TypeScript elides imports.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tangle_core::Project;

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
pub fn strip_jsonc(text: &str) -> String {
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

/// What tangle reads from one tsconfig (after `extends`).
#[derive(Debug, Clone, Default)]
struct Loaded {
    elision: Elision,
    /// `outDir` / `rootDir`, relative to the project root.
    out_dir: Option<PathBuf>,
    root_dir: Option<PathBuf>,
}

/// Resolves the elision options for each directory from its nearest `tsconfig.json`.
pub struct Tsconfigs<'p> {
    project: &'p Project,
    by_file: HashMap<PathBuf, Loaded>,
    by_dir: HashMap<PathBuf, Elision>,
}

impl<'p> Tsconfigs<'p> {
    pub fn new(project: &'p Project) -> Self {
        Tsconfigs {
            project,
            by_file: HashMap::new(),
            by_dir: HashMap::new(),
        }
    }

    /// Options for a source file in `dir` (relative to the root).
    pub fn for_dir(&mut self, dir: &Path) -> Elision {
        if let Some(e) = self.by_dir.get(dir) {
            return *e;
        }
        let config = dir.join("tsconfig.json");
        let elision = if self.project.contains(&config) {
            self.load(&config, 0).elision
        } else {
            match dir.parent() {
                Some(parent) => self.for_dir(parent),
                None => Elision::default(),
            }
        };
        self.by_dir.insert(dir.to_path_buf(), elision);
        elision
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

    fn load(&mut self, config: &Path, depth: usize) -> Loaded {
        if let Some(l) = self.by_file.get(config) {
            return l.clone();
        }
        let json: serde_json::Value = self
            .project
            .read(config)
            .ok()
            .and_then(|t| serde_json::from_str(&strip_jsonc(&t)).ok())
            .unwrap_or_default();
        let dir = config.parent().unwrap_or(Path::new("")).to_path_buf();
        // Inherited first, then this file's own options override.
        let mut loaded = Loaded::default();
        if depth < 8 {
            let extends: Vec<String> = match json.get("extends") {
                Some(serde_json::Value::String(s)) => vec![s.clone()],
                Some(serde_json::Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
                _ => Vec::new(),
            };
            for base in extends {
                // Only project-relative bases can be read; package bases (`@tsconfig/node20`)
                // rarely set these options.
                if !base.starts_with('.') {
                    continue;
                }
                let mut path = normalize(&dir.join(&base));
                if path.extension().is_none_or(|e| e != "json") {
                    path.set_extension("json");
                }
                if self.project.contains(&path) {
                    loaded = self.load(&path, depth + 1);
                }
            }
        }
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
            // Paths are relative to the config that declares them.
            let path = |name: &str| opts.get(name).and_then(|v| v.as_str()).map(|p| normalize(&dir.join(p)));
            if let Some(p) = path("outDir") {
                loaded.out_dir = Some(p);
            }
            if let Some(p) = path("rootDir") {
                loaded.root_dir = Some(p);
            }
        }
        self.by_file.insert(config.to_path_buf(), loaded.clone());
        loaded
    }
}

/// Normalize `a/./b/../c` to `a/c` without touching the filesystem.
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

#[cfg(test)]
mod tests {
    use super::strip_jsonc;

    #[test]
    fn strips_comments_and_trailing_commas() {
        let text = "{\n  // a comment\n  \"a\": \"x // not a comment\", /* block */\n  \"b\": [1, 2,],\n}\n";
        let v: serde_json::Value = serde_json::from_str(&strip_jsonc(text)).unwrap();
        assert_eq!(v["a"], "x // not a comment");
        assert_eq!(v["b"].as_array().unwrap().len(), 2);
    }
}
