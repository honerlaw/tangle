//! External rules: tools tangle runs and reads. Phase 3 brings the native linters (Biome,
//! ESLint, tsc, Ruff, ty, rustfmt, clippy), run from the repository's own install at its
//! lockfile versions; each enabled by an `[external.<tool>]` section.
//!
//! ```toml
//! [external.eslint]
//! roots = [".", "packages/frontend"]   # one run per root, under that root's eslint.config
//!
//! [external.tsc]
//! projects = ["packages/api/tsconfig.json", "packages/api/tsconfig.test.json"]
//! ```
//!
//! Every job runs in one pool, `--jobs` wide. A finding's rule id is `<tool>/<check>`
//! (`eslint/no-console`, `tsc/TS2322`, `ruff/F401`), so it takes exemptions and baseline
//! entries like any other. A missing install, a version the lockfile does not record, a tool
//! that evaluated nothing or exited outside its documented codes: each is a run error.

pub mod directives;
pub mod install;
pub mod tools;

use anyhow::{Context as _, Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use tangle_core::{Config, Finding, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};
use tools::{Job, NATIVE, Output, Raw, Tool};

/// The configured tools.
pub struct External {
    tools: Vec<(&'static Tool, toml::Table)>,
    jobs: usize,
}

/// The tools `[external.<name>]` sections enable. `jobs` is the pool width.
pub fn from_config(config: &Config, jobs: usize) -> Result<External> {
    let mut tools = Vec::new();
    for (name, table) in &config.external {
        let Some(tool) = NATIVE.iter().find(|t| t.name == name) else {
            let known: Vec<&str> = NATIVE.iter().map(|t| t.name).collect();
            bail!("[external.{name}]: unknown tool (known: {})", known.join(", "));
        };
        // Reading the scope validates the table's shape before anything runs.
        (tool.scope)(table)?;
        tools.push((tool, table.clone()));
    }
    Ok(External {
        tools,
        jobs: jobs.max(1),
    })
}

impl Rule for External {
    fn rules(&self) -> Vec<RuleInfo> {
        self.tools
            .iter()
            .map(|(t, _)| RuleInfo {
                id: t.family,
                summary: t.summary,
                default_severity: Severity::Error,
                options: &[],
            })
            .collect()
    }

    fn check(&self, ws: &Workspace<'_>, _ctx: &RuleContext<'_>) -> Result<Vec<Finding>> {
        let root = ws.root();
        let mut jobs: Vec<Job> = Vec::new();
        for (tool, table) in &self.tools {
            jobs.extend((tool.plan)(root, table)?);
        }
        jobs.sort_by_key(|j| std::cmp::Reverse(j.weight));
        let raws = run_pool(jobs, root, self.jobs)?;
        // A tool may report a file outside the repository's own tree (one it reached through
        // a symlink or an ignored directory): tangle checks only the workspace.
        let known: std::collections::HashSet<&Path> = ws.files().iter().map(PathBuf::as_path).collect();
        // Overlapping runs (two tsconfigs that both include `src/`) report one problem twice.
        let mut seen = std::collections::HashSet::new();
        let mut findings: Vec<Finding> = raws
            .into_iter()
            .filter(|(_, raw)| raw.file.as_os_str().is_empty() || known.contains(raw.file.as_path()))
            .filter(|(tool, raw)| {
                seen.insert((
                    *tool,
                    raw.code.clone(),
                    raw.file.clone(),
                    raw.line,
                    raw.column,
                    raw.message.clone(),
                ))
            })
            .map(|(tool, raw)| finding(tool, raw))
            .collect();
        findings.extend(self.uncited_directives(ws)?);
        Ok(findings)
    }
}

impl External {
    fn uncited_directives(&self, ws: &Workspace<'_>) -> Result<Vec<Finding>> {
        let records = ws.config().record_prefixes();
        let mut out = Vec::new();
        for (tool, table) in &self.tools {
            let dirs: Vec<PathBuf> = (tool.scope)(table)?
                .iter()
                .map(|d| PathBuf::from(d.trim_start_matches("./").trim_start_matches('.')))
                .collect();
            for rel in ws.files() {
                if !tool.directives.reads(rel) || !dirs.iter().any(|d| rel.starts_with(d)) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(ws.root().join(rel)) else {
                    continue;
                };
                out.extend(directives::uncited(
                    tool.name,
                    tool.directives,
                    rel,
                    &text,
                    ws.root(),
                    &records,
                ));
            }
        }
        Ok(out)
    }
}

fn finding(tool: &str, raw: Raw) -> Finding {
    let rule_id = format!("{tool}/{}", raw.code);
    let file = raw.file.to_string_lossy().replace('\\', "/");
    Finding {
        fingerprint: fingerprint(&rule_id, &[format!("{file}\u{1f}{}", raw.message)]),
        rule_id,
        severity: Severity::Error,
        message: raw.message,
        location: Site {
            file: raw.file,
            span: Span {
                start_line: raw.line,
                start_column: raw.column,
                end_line: raw.line,
                end_column: raw.column,
            },
        },
        related: Vec::new(),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

/// Run every job, `width` at a time, and parse each as it finishes. The first failure wins,
/// but every started job is waited for.
/// What a job reported, each with the tool that reported it.
type Reported = Vec<(&'static str, Raw)>;

fn run_pool(jobs: Vec<Job>, root: &Path, width: usize) -> Result<Reported> {
    let queue = Mutex::new(jobs.into_iter().collect::<std::collections::VecDeque<_>>());
    let results: Mutex<Vec<Result<Reported>>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..width {
            s.spawn(|| {
                loop {
                    let Some(job) = queue.lock().expect("queue").pop_front() else {
                        break;
                    };
                    let r = run_one(&job, root).with_context(|| job.label.clone());
                    results.lock().expect("results").push(r);
                }
            });
        }
    });
    let mut all = Vec::new();
    for r in results.into_inner().expect("results") {
        all.extend(r?);
    }
    Ok(all)
}

fn run_one(job: &Job, root: &Path) -> Result<Reported> {
    let started = std::time::Instant::now();
    let out = Command::new(&job.program)
        .args(&job.args)
        .current_dir(&job.cwd)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| anyhow!("cannot run {}: {e}", job.program.display()))?;
    if std::env::var_os("TANGLE_TIMINGS").is_some() {
        eprintln!("tangle: {} took {:.1}s", job.label, started.elapsed().as_secs_f64());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let raws = (job.parse)(&Output {
        code: out.status.code(),
        stdout: &stdout,
        stderr: &stderr,
        cwd: &job.cwd,
        root,
    })?;
    Ok(raws
        .into_iter()
        .filter(|r| job.warnings || !r.warning)
        .map(|r| (job.tool, r))
        .collect())
}
