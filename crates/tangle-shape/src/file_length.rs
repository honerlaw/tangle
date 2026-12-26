//! `file-length`: files stay under a line limit: 200 lines of code for every source file, or the
//! limits a repository sets per glob.
//!
//! Each limit is `{ paths, exclude, max, count }`. `count = "all"` counts every line, as
//! Python's `str.splitlines()` does (any file type); `count = "code"` skips blank and
//! comment-only lines, as ESLint's `max-lines` with `skipBlankLines` and `skipComments` does
//! (TypeScript, JavaScript, Python and Rust). A file takes the first limit that selects it.

use crate::lang::{Lang, code_lines, is_declaration, physical_lines};
use crate::select::FileSet;
use rayon::prelude::*;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tangle_core::conventions::is_record;
use tangle_core::{Finding, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};

pub const FILE_LENGTH: RuleInfo = RuleInfo {
    id: "file-length",
    summary: "A file is longer than its limit (200 lines of code unless `limits` says otherwise)",
    default_severity: Severity::Error,
    options: &["limits"],
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    /// Default: [`DEFAULT_MAX`] lines of code for every file tangle parses.
    #[serde(default)]
    limits: Option<Vec<Limit>>,
}

const DEFAULT_MAX: usize = 200;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Limit {
    paths: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    max: usize,
    #[serde(default)]
    count: Count,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Count {
    #[default]
    All,
    Code,
}

pub struct FileLength;

impl Rule for FileLength {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![FILE_LENGTH]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = ctx.severity(&FILE_LENGTH) else {
            return Ok(Vec::new());
        };
        let o: Options = ctx.options(FILE_LENGTH.id)?;
        let written = o.limits.is_some();
        let limits = o.limits.unwrap_or_else(|| {
            vec![Limit {
                paths: Vec::new(),
                exclude: Vec::new(),
                max: DEFAULT_MAX,
                count: Count::Code,
            }]
        });
        if limits.is_empty() {
            anyhow::bail!("[rules.file-length] `limits` is empty: leave it out for the default limit");
        }
        let judged = |f: &Path| !is_record(f) && (written || (Lang::for_path(f).is_some() && !is_declaration(f)));
        // Each file takes the first limit that selects it.
        let mut jobs: Vec<(&PathBuf, &Limit)> = Vec::new();
        let mut taken = std::collections::BTreeSet::new();
        for limit in &limits {
            let set = FileSet::new(&format!("[rules.{}]", FILE_LENGTH.id), &limit.paths, &limit.exclude)?;
            for f in set.select(ws.files(), judged)? {
                if taken.insert(f) {
                    jobs.push((f, limit));
                }
            }
        }
        let project = ws.project();
        let found: Vec<Option<Finding>> = jobs
            .par_iter()
            .map(|(rel, limit)| -> anyhow::Result<Option<Finding>> {
                let text = project.read(rel)?;
                let lines = match limit.count {
                    Count::All => physical_lines(&text),
                    Count::Code => {
                        let lang = Lang::for_path(rel).ok_or_else(|| {
                            anyhow::anyhow!(
                                "[rules.file-length] count = \"code\" selects {}, which tangle cannot parse; use count = \"all\" for it",
                                rel.display()
                            )
                        })?;
                        code_lines(lang, &text).unwrap_or_else(|| physical_lines(&text))
                    }
                };
                Ok((lines > limit.max).then(|| finding(rel, lines, limit, severity)))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(found.into_iter().flatten().collect())
    }
}

fn finding(rel: &Path, lines: usize, limit: &Limit, severity: Severity) -> Finding {
    let what = match limit.count {
        Count::All => "lines",
        Count::Code => "lines of code",
    };
    let line = limit.max as u32 + 1;
    Finding {
        rule_id: FILE_LENGTH.id.to_string(),
        severity,
        message: format!("{lines} {what}, over the limit of {}: split the file", limit.max),
        location: Site {
            file: rel.to_path_buf(),
            span: Span {
                start_line: line,
                start_column: 1,
                end_line: line,
                end_column: 1,
            },
        },
        related: Vec::new(),
        fingerprint: fingerprint(FILE_LENGTH.id, &[rel.to_string_lossy().replace('\\', "/")]),
        // No metric: a long file's every edit would otherwise move its baseline entry.
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}
