//! How tsgolint finds the project it judges a file in.

use super::project::Project;
use crate::paths::slash;
use crate::tsconfig;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// A `tsconfig.json` as tsgolint's walk meets it.
#[derive(Debug, Clone)]
pub(super) struct Found {
    /// It checks no file itself (`"files": []`, no `include`), only what it references does.
    solution: bool,
    /// Itself, then every project it references, nearest first.
    pub(super) closure: Vec<String>,
}

impl Found {
    pub(super) fn read(root: &Path, start: &str) -> Self {
        let mut closure = vec![start.to_string()];
        let mut queue = VecDeque::from([start.to_string()]);
        let mut solution = false;
        while let Some(at) = queue.pop_front() {
            let config = std::fs::read_to_string(root.join(&at))
                .ok()
                .and_then(|t| tsconfig::jsonc(&t));
            let Some(config) = config else { continue };
            if at == start {
                solution = tsconfig::is_solution(&config);
            }
            for target in tsconfig::reference_targets(Path::new(&at), &config) {
                if root.join(&target).is_file() && !closure.contains(&target) {
                    closure.push(target.clone());
                    queue.push_back(target);
                }
            }
        }
        Found { solution, closure }
    }
}

/// The listed projects; `None` for one that could not be read.
pub(super) struct Listed<'a> {
    pub(super) root: &'a Path,
    pub(super) projects: BTreeMap<String, Option<Project>>,
    pub(super) found: HashMap<PathBuf, Option<Found>>,
}

impl Listed<'_> {
    /// The listed project tsgolint judges `file` in, or `None` when it would judge it anywhere
    /// else. Its walk: the nearest `tsconfig.json` above the file, or what that one references,
    /// if it includes the file; else the next one up.
    pub(super) fn takes(&mut self, file: &Path) -> Option<String> {
        let name = slash(file);
        for dir in file.ancestors().skip(1) {
            let root = self.root;
            let found = self.found.entry(dir.to_path_buf()).or_insert_with(|| {
                let at = dir.join("tsconfig.json");
                root.join(&at).is_file().then(|| Found::read(root, &slash(&at)))
            });
            let Some(found) = found else { continue };
            let listed: Vec<(&String, &Option<Project>)> = found
                .closure
                .iter()
                .filter_map(|p| self.projects.get_key_value(p))
                .collect();
            let own = found.closure.first().is_some_and(|p| self.projects.contains_key(p));
            if !own && (!found.solution || listed.is_empty()) {
                return None;
            }
            let includes = listed
                .iter()
                .find(|(_, p)| p.as_ref().is_some_and(|p| p.files.contains(&name)));
            if let Some((project, _)) = includes {
                return Some((*project).clone());
            }
            // One that could not be read may include it.
            if listed.iter().any(|(_, p)| p.is_none()) {
                return None;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oxlint::fixture::tree;

    #[test]
    fn a_file_goes_to_the_project_tsgolint_would_judge_it_in() {
        let t = tree(
            "walk",
            &[
                ("plain/tsconfig.json", "{}"),
                // A solution: what it references judges the file.
                (
                    "app/tsconfig.json",
                    r#"{ "files": [], "references": [{ "path": "./tsconfig.app.json" }, { "path": "./tsconfig.node.json" }] }"#,
                ),
                ("app/tsconfig.app.json", "{}"),
                ("app/tsconfig.node.json", "{}"),
                ("parent/tsconfig.json", "{}"),
                ("parent/listed/tsconfig.json", "{}"),
                ("parent/unlisted/tsconfig.json", "{}"),
                ("parent/broken/tsconfig.json", "{}"),
                ("elsewhere/tsconfig.json", r#"{ "files": [], "references": [] }"#),
            ],
        );
        let project = |files: &[&str]| {
            Some(Project {
                files: files.iter().map(|f| (*f).to_string()).collect(),
                strict: Default::default(),
            })
        };
        let mut listed = Listed {
            root: &t.dir,
            projects: BTreeMap::from([
                ("plain/tsconfig.json".into(), project(&["plain/a.ts"])),
                ("app/tsconfig.app.json".into(), project(&["app/src/a.ts"])),
                ("app/tsconfig.node.json".into(), project(&["app/vite.config.ts"])),
                (
                    "parent/tsconfig.json".into(),
                    project(&[
                        "parent/a.ts",
                        "parent/listed/other.ts",
                        "parent/unlisted/b.ts",
                        "parent/broken/c.ts",
                    ]),
                ),
                ("parent/listed/tsconfig.json".into(), project(&["parent/listed/own.ts"])),
                ("parent/broken/tsconfig.json".into(), None),
            ]),
            found: HashMap::new(),
        };
        let cases = [
            ("plain/a.ts", Some("plain/tsconfig.json")),
            ("plain/not-included.ts", None),
            ("app/src/a.ts", Some("app/tsconfig.app.json")),
            ("app/vite.config.ts", Some("app/tsconfig.node.json")),
            ("parent/a.ts", Some("parent/tsconfig.json")),
            ("parent/listed/own.ts", Some("parent/listed/tsconfig.json")),
            // The nearer one is listed but does not include it: the next one up does.
            ("parent/listed/other.ts", Some("parent/tsconfig.json")),
            // The nearer one is not ours to ask: tsgolint may judge the file there.
            ("parent/unlisted/b.ts", None),
            ("parent/broken/c.ts", None),
            ("elsewhere/a.ts", None),
            ("root.ts", None),
        ];
        for (file, want) in cases {
            assert_eq!(listed.takes(Path::new(file)).as_deref(), want, "{file}");
        }
    }
}
