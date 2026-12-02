//! A selector yields `(value, site)` items. It only selects; it never computes.
//!
//! ```toml
//! { files = "infra/k8s/**/*.yaml", query = "$[?kind=='ScaledJob']..image" }
//! { files = "packages/api/src/env.ts", const = "REQUIRED_ENV" }
//! { files = ".github/workflows/*.yml", query = "$..run", regex = "uv run (\\S+)" }
//! { files = "src/**/*.py", pattern = "os.environ[$KEY]", capture = "KEY" }
//! { files = "migrations/*.sql", path = "stem" }
//! { values = ["a", "b"] }
//! ```
//!
//! - **Sources.** A selector has at most one of `query`, `const`, `pattern`, `path` or
//!   `values`. With none, `regex` runs over the files' text.
//! - **`regex`** narrows any source: each value is searched, and each match yields the
//!   `capture` group (a name or number), or group 1 when there is one, or the whole match.
//! - **Floors.** Every `files` entry must select a file, and the selector must yield at least
//!   `min` items (default 1), so a check whose selector drifted fails rather than passing on
//!   nothing.

use crate::consts;
use crate::doc::{Documents, Format};
use crate::pattern::CodePattern;
use crate::query::Query;
use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tangle_core::{Site, Span};
use tangle_shape::Lang;
use tangle_shape::select::FileSet;

/// One string or several.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn to_vec(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

/// What a path projection keeps of a file's path.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PathPart {
    /// The project-relative path.
    Path,
    /// The file name.
    Name,
    /// The file name without its last extension.
    Stem,
    /// The directory.
    Dir,
    /// The directory's last component.
    DirName,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SelectorSpec {
    pub files: Option<OneOrMany>,
    pub exclude: Option<OneOrMany>,
    pub query: Option<String>,
    /// Parse the files as this format instead of by extension: `yaml`, `json`, `toml`.
    pub format: Option<String>,
    #[serde(rename = "const")]
    pub constant: Option<String>,
    pub pattern: Option<String>,
    pub path: Option<PathPart>,
    /// With `path`: strip this directory prefix (`relative-to = "infra/k8s"`).
    pub relative_to: Option<String>,
    pub values: Option<Vec<String>>,
    pub regex: Option<String>,
    pub capture: Option<toml_capture::Capture>,
    /// With `pattern`: regexes a metavariable's text must match (`where = { M = "^info$" }`).
    #[serde(rename = "where", default)]
    pub constraints: std::collections::BTreeMap<String, String>,
    pub min: Option<usize>,
}

impl Selector {
    /// Where it is configured.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Whether it selects a pinned list rather than reading files.
    pub fn is_pinned(&self) -> bool {
        self.files.is_none()
    }

    /// Whether `rel` is among the files it reads.
    pub fn reads(&self, rel: &Path) -> bool {
        self.files.as_ref().is_some_and(|f| f.matches(rel))
    }
}

/// `capture = "NAME"` or `capture = 2`.
pub mod toml_capture {
    use serde::Deserialize;

    #[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
    #[serde(untagged)]
    pub enum Capture {
        Name(String),
        Index(usize),
    }
}

use toml_capture::Capture;

/// One selected value and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub value: String,
    pub site: Site,
}

impl Item {
    fn at(value: String, file: &Path, line: u32) -> Self {
        Item {
            value,
            site: Site {
                file: file.to_path_buf(),
                span: Span {
                    start_line: line,
                    start_column: 1,
                    end_line: line,
                    end_column: 1,
                },
            },
        }
    }
}

enum Source {
    Text,
    Query(Query, Option<Format>),
    Const(String),
    Pattern(String),
    Path(PathPart, Option<String>),
    Values(Vec<String>),
}

/// A compiled selector.
pub struct Selector {
    /// Where it is configured, for messages: `check \`x\` select 2`.
    owner: String,
    files: Option<FileSet>,
    source: Source,
    regex: Option<Regex>,
    capture: Option<Capture>,
    constraints: Vec<(String, Regex)>,
    min: usize,
}

/// What every selector of a run shares.
pub struct Context<'a> {
    pub root: &'a Path,
    pub files: &'a [PathBuf],
    pub documents: &'a Documents,
}

/// The items a selector found, and the files it read.
#[derive(Debug, Default)]
pub struct Selection {
    pub items: Vec<Item>,
    pub files: Vec<PathBuf>,
}

impl Selector {
    pub fn new(owner: &str, spec: &SelectorSpec) -> Result<Self> {
        let sources = [
            spec.query.is_some(),
            spec.constant.is_some(),
            spec.pattern.is_some(),
            spec.path.is_some(),
            spec.values.is_some(),
        ];
        if sources.iter().filter(|s| **s).count() > 1 {
            bail!("{owner}: use one of `query`, `const`, `pattern`, `path` or `values`");
        }
        let source = if let Some(q) = &spec.query {
            let format = spec
                .format
                .as_deref()
                .map(|f| match f {
                    "yaml" => Ok(Format::Yaml),
                    "json" => Ok(Format::Json),
                    "toml" => Ok(Format::Toml),
                    other => Err(anyhow!("{owner}: unknown format `{other}` (yaml, json, toml)")),
                })
                .transpose()?;
            Source::Query(Query::parse(q).with_context(|| owner.to_string())?, format)
        } else if let Some(c) = &spec.constant {
            Source::Const(c.clone())
        } else if let Some(p) = &spec.pattern {
            Source::Pattern(p.clone())
        } else if let Some(part) = spec.path {
            Source::Path(part, spec.relative_to.clone())
        } else if let Some(v) = &spec.values {
            Source::Values(v.clone())
        } else if spec.regex.is_some() {
            Source::Text
        } else {
            bail!("{owner}: needs a `query`, `const`, `pattern`, `path`, `values` or `regex`");
        };
        if spec.format.is_some() && spec.query.is_none() {
            bail!("{owner}: `format` only applies to a `query`");
        }
        if spec.relative_to.is_some() && spec.path.is_none() {
            bail!("{owner}: `relative-to` only applies to a `path`");
        }
        let needs_files = !matches!(source, Source::Values(_));
        let files = match (&spec.files, needs_files) {
            (Some(f), true) => Some(FileSet::per_component(
                owner,
                &f.to_vec(),
                &spec.exclude.as_ref().map(OneOrMany::to_vec).unwrap_or_default(),
            )?),
            (None, true) => bail!("{owner}: needs `files`"),
            (Some(_), false) => bail!("{owner}: `values` takes no `files`"),
            (None, false) => None,
        };
        let regex = spec
            .regex
            .as_deref()
            .map(|r| Regex::new(r).with_context(|| format!("{owner}: invalid regex")))
            .transpose()?;
        if let (Some(Capture::Name(n)), Some(re)) = (&spec.capture, &regex)
            && !re.capture_names().any(|c| c == Some(n.as_str()))
        {
            bail!("{owner}: the regex has no group named `{n}`");
        }
        if spec.capture.is_some() && regex.is_none() && spec.pattern.is_none() {
            bail!("{owner}: `capture` needs a `regex` or a `pattern`");
        }
        if let (Some(Capture::Index(_)), None, Some(_)) = (&spec.capture, &regex, &spec.pattern) {
            bail!("{owner}: a pattern captures a metavariable by name: `capture = \"NAME\"`");
        }
        if !spec.constraints.is_empty() && spec.pattern.is_none() {
            bail!("{owner}: `where` constrains a `pattern`'s metavariables");
        }
        let constraints = spec
            .constraints
            .iter()
            .map(|(var, re)| {
                Ok((
                    var.trim_start_matches('$').to_string(),
                    Regex::new(re).with_context(|| format!("{owner}: invalid regex for `{var}`"))?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Selector {
            constraints,
            owner: owner.to_string(),
            files,
            source,
            regex,
            capture: spec.capture.clone(),
            min: spec.min.unwrap_or(1),
        })
    }

    /// Select, enforcing both floors: every `files` entry selects a file, and at least `min`
    /// items are found.
    pub fn select(&self, cx: &Context<'_>) -> Result<Selection> {
        let selection = self.select_any(cx)?;
        if selection.items.len() < self.min {
            bail!(
                "{} selected {} item(s) in {} file(s), fewer than its floor of {}: the files or the selector have drifted",
                self.owner,
                selection.items.len(),
                selection.files.len(),
                self.min
            );
        }
        Ok(selection)
    }

    /// Select with only the files floor: for a check where finding nothing is itself the
    /// verdict (a forbidden pattern found nowhere, a required one missing).
    pub fn select_any(&self, cx: &Context<'_>) -> Result<Selection> {
        let Some(set) = &self.files else {
            let Source::Values(v) = &self.source else {
                unreachable!("only `values` has no files")
            };
            let items = v.iter().map(|s| Item::at(s.clone(), Path::new(""), 0)).collect();
            return Ok(Selection {
                items: self.refine(items),
                files: Vec::new(),
            });
        };
        let files: Vec<PathBuf> = set.select(cx.files, |_| true)?.into_iter().cloned().collect();
        let per_file: Vec<Vec<Item>> = files
            .par_iter()
            .map(|f| {
                self.items_in(cx, f)
                    .with_context(|| format!("{}: {}", self.owner, f.display()))
            })
            .collect::<Result<_>>()?;
        let items = per_file.into_iter().flatten().collect();
        Ok(Selection {
            items: self.refine(items),
            files,
        })
    }

    fn items_in(&self, cx: &Context<'_>, rel: &Path) -> Result<Vec<Item>> {
        let read = || std::fs::read_to_string(cx.root.join(rel)).with_context(|| "cannot read".to_string());
        let lang = || Lang::for_path(rel).ok_or_else(|| anyhow!("is not TypeScript/JavaScript, Python or Rust"));
        Ok(match &self.source {
            Source::Text => {
                // A text scan reads every file a glob selects; one that is not UTF-8 (an
                // image, an archive) holds no text to match.
                let bytes = std::fs::read(cx.root.join(rel)).context("cannot read")?;
                let Ok(text) = String::from_utf8(bytes) else {
                    return Ok(Vec::new());
                };
                // The regex runs over the whole text, so lines come from match offsets.
                return Ok(self.matches_in(&text, rel, 1));
            }
            Source::Query(q, format) => {
                let docs = cx.documents.load(rel, *format)?;
                docs.iter()
                    .flat_map(|d| q.select(d))
                    .map(|n| Item::at(n.canonical(), rel, n.line))
                    .collect()
            }
            Source::Const(name) => consts::require(lang()?, &read()?, name)?
                .into_iter()
                .map(|l| Item::at(l.value, rel, l.line))
                .collect(),
            Source::Pattern(p) => {
                let pattern = CodePattern::new(lang()?, p)?;
                let capture = match &self.capture {
                    Some(Capture::Name(n)) if self.regex.is_none() => Some(n.as_str()),
                    _ => None,
                };
                pattern
                    .find_where(&read()?, capture, &self.constraints)
                    .into_iter()
                    .map(|m| Item::at(m.text, rel, m.line))
                    .collect()
            }
            Source::Path(part, relative_to) => {
                vec![Item::at(project(rel, *part, relative_to.as_deref())?, rel, 1)]
            }
            Source::Values(_) => unreachable!("`values` reads no file"),
        })
    }

    /// Apply `regex` to each item of a source other than plain text.
    fn refine(&self, items: Vec<Item>) -> Vec<Item> {
        if self.regex.is_none() || matches!(self.source, Source::Text) {
            return items;
        }
        items
            .into_iter()
            .flat_map(|item| {
                let line = item.site.span.start_line;
                self.matches_in(&item.value, &item.site.file, line)
            })
            .collect()
    }

    /// Every regex match in `text`, whose first line is `first_line`.
    fn matches_in(&self, text: &str, file: &Path, first_line: u32) -> Vec<Item> {
        let re = self.regex.as_ref().expect("a regex");
        re.captures_iter(text)
            .filter_map(|c| {
                let m = match &self.capture {
                    Some(Capture::Name(n)) => c.name(n),
                    Some(Capture::Index(i)) => c.get(*i),
                    None if c.len() > 1 => c.get(1),
                    None => c.get(0),
                }?;
                let line = first_line + text[..m.start()].matches('\n').count() as u32;
                Some(Item::at(m.as_str().to_string(), file, line))
            })
            .collect()
    }
}

/// A path projection.
fn project(rel: &Path, part: PathPart, relative_to: Option<&str>) -> Result<String> {
    let rel = match relative_to {
        Some(base) => rel
            .strip_prefix(base.trim_end_matches('/'))
            .map_err(|_| anyhow!("is not under `relative-to` {base}"))?,
        None => rel,
    };
    let s = |p: Option<&std::ffi::OsStr>| p.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
    let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    Ok(match part {
        PathPart::Path => slash(rel),
        PathPart::Name => s(rel.file_name()),
        PathPart::Stem => s(rel.file_stem()),
        PathPart::Dir => rel.parent().map(slash).unwrap_or_default(),
        PathPart::DirName => s(rel.parent().and_then(Path::file_name)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> (tempdir::Dir, Vec<PathBuf>) {
        let dir = tempdir::Dir::new();
        for (p, text) in files {
            let path = dir.0.join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let mut rels: Vec<PathBuf> = files.iter().map(|(p, _)| PathBuf::from(p)).collect();
        rels.sort();
        (dir, rels)
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static N: AtomicUsize = AtomicUsize::new(0);
                let p = std::env::temp_dir().join(format!(
                    "tangle-select-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::SeqCst)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn values(spec: &str, files: &[(&str, &str)]) -> Result<Vec<(String, String, u32)>> {
        let (dir, rels) = tree(files);
        let spec: SelectorSpec = toml::from_str(spec).unwrap();
        let docs = Documents::new(&dir.0);
        let cx = Context {
            root: &dir.0,
            files: &rels,
            documents: &docs,
        };
        let sel = Selector::new("check `t`", &spec)?.select(&cx)?;
        Ok(sel
            .items
            .into_iter()
            .map(|i| (i.value, i.site.file.display().to_string(), i.site.span.start_line))
            .collect())
    }

    #[test]
    fn each_source_selects_with_sites() {
        let files = [
            (
                "k8s/a.yaml",
                "kind: Deployment\nimage: x:1\n---\nkind: Job\nimage: y:2\n",
            ),
            (
                "ci.yml",
                "jobs:\n  t:\n    steps:\n      - run: |\n          uv run pytest\n          uv run ruff\n",
            ),
            ("src/env.py", "REQUIRED = ('A', 'B')\nimport os\nos.environ['C']\n"),
            ("migrations/0001_init.sql", "--\n"),
        ];
        let v = |s: &str| values(s, &files).unwrap();
        assert_eq!(
            v(r#"files = "k8s/*.yaml"
query = "$[?kind=='Job'].image""#),
            [("y:2".into(), "k8s/a.yaml".into(), 5)]
        );
        // A regex over a query's value counts lines from where the value starts.
        assert_eq!(
            v(r#"files = "ci.yml"
query = "$..run"
regex = 'uv run (\S+)'"#),
            [
                ("pytest".into(), "ci.yml".into(), 5),
                ("ruff".into(), "ci.yml".into(), 6)
            ]
        );
        assert_eq!(
            v(r#"files = "src/*.py"
const = "REQUIRED""#)
            .iter()
            .map(|t| t.0.as_str())
            .collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(
            v(r#"files = "src/*.py"
pattern = "os.environ[$K]"
capture = "K""#)[0]
                .0,
            "'C'"
        );
        assert_eq!(
            v(r#"files = "migrations"
path = "stem""#)[0]
                .0,
            "0001_init"
        );
        assert_eq!(
            v(r#"files = "migrations/*.sql"
path = "path"
relative-to = "migrations"
regex = '^(\d+)_'"#)[0]
                .0,
            "0001"
        );
        assert_eq!(
            v(r#"values = ["a", "b"]"#)
                .iter()
                .map(|t| t.0.as_str())
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(
            v(r#"files = "src/env.py"
regex = 'os\.environ\[.(\w+)'"#)[0],
            ("C".into(), "src/env.py".into(), 3)
        );
    }

    #[test]
    fn floors_and_bad_specs_fail() {
        let files = [("k8s/a.yaml", "kind: Job\n")];
        let err = |s: &str| values(s, &files).unwrap_err().to_string();
        assert!(
            err(r#"files = "k8s/*.yaml"
query = "$.image""#)
            .contains("selected 0 item(s) in 1 file(s), fewer than its floor of 1")
        );
        assert!(
            err(r#"files = ["k8s/*.yaml", "gone/*.yaml"]
query = "$.kind""#)
            .contains("paths entry \"gone/*.yaml\" matches no file")
        );
        assert!(
            err(r#"files = "k8s/*.yaml"
query = "$.kind"
const = "X""#)
            .contains("use one of")
        );
        assert!(err(r#"query = "$.kind""#).contains("needs `files`"));
        assert!(
            err(r#"files = "k8s/*.yaml"
regex = '(a)'
capture = "x""#)
            .contains("no group named `x`")
        );
        assert_eq!(
            values(
                r#"files = "k8s/*.yaml"
query = "$.image"
min = 0"#,
                &files
            )
            .unwrap(),
            []
        );
    }
}
