//! The native linters: how each is configured, located, run and read.
//!
//! Each runs under the repository's own configuration (`biome.json`, `eslint.config.*`,
//! `tsconfig.json`, `pyproject.toml`, `rustfmt.toml`, …) from the directory it is configured
//! for. A tool that cannot have evaluated anything, or exits outside its documented codes, is
//! a run error, never a pass.

use crate::catalog::Unavailable;
use crate::install::{self, Installed};
use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One problem a tool reported, with its path relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    pub code: String,
    pub message: String,
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
    /// The tool rated it a warning, which fails the run only where the job counts warnings.
    pub warning: bool,
}

/// What a finished job produced.
pub struct Output<'a> {
    pub code: Option<i32>,
    pub stdout: &'a str,
    pub stderr: &'a str,
    pub cwd: &'a Path,
    pub root: &'a Path,
}

/// One process to run.
pub struct Job {
    pub tool: &'static str,
    /// `eslint in packages/frontend`, for errors.
    pub label: String,
    pub cwd: PathBuf,
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Bigger runs start first, so the slowest job does not start last.
    pub weight: u32,
    pub parse: Parser,
    /// Whether the tool's warnings are findings (`eslint --max-warnings 0`), or only its errors.
    pub warnings: bool,
    /// Variables set for this run.
    pub env: Vec<(String, String)>,
    /// Remove every variable an outside tool reads as configuration (`SHELLCHECK_OPTS`,
    /// `CKV_*`, …), so a developer's shell cannot change what a run counts.
    pub hermetic: bool,
}

/// Reads one finished job.
pub type Parser = std::sync::Arc<dyn Fn(&Output<'_>) -> Result<Vec<Raw>> + Send + Sync>;

/// What a tool plans its jobs from.
pub struct Ctx<'a> {
    pub root: &'a Path,
    /// The workspace's files, project-relative.
    pub files: &'a [PathBuf],
    /// A directory for generated configs and rendered manifests, removed after the run.
    pub scratch: &'a Path,
    /// The rendered kustomize roots, when `[external.kustomize]` is configured.
    pub k8s: Option<&'a crate::kustomize::Rendered>,
    /// tangle's `exclude` globs, which the tools tangle owns carry into their configs.
    pub exclude: &'a [String],
    /// Whether tsc runs (configured or detected, and not switched off), whatever `--only`
    /// selects: Biome's config depends on it.
    pub tsc: bool,
    /// Whether the tool being planned was detected, with no `[external.<tool>]` section: an input
    /// it cannot read is then reported ([`Ctx::unreadable`]), not the end of the run.
    pub detected: bool,
    /// Whether a detected kustomization could not be built, so nothing reads the cluster this run.
    pub k8s_broken: bool,
    /// The inputs a detected tool's planner could not read.
    pub unread: std::cell::RefCell<Vec<String>>,
}

impl Ctx<'_> {
    /// An input the planner cannot read: the run's error for a configured tool; for a detected
    /// one, noted, so the planner skips it and plans the rest.
    pub(crate) fn unreadable(&self, e: anyhow::Error) -> Result<()> {
        if !self.detected {
            return Err(e);
        }
        self.unread.borrow_mut().push(format!("{e:#}"));
        Ok(())
    }

    /// Nothing for a tool to lint: an error when it is configured, nothing to run when detected.
    pub(crate) fn nothing(&self, tool: &str, what: &str) -> Result<Vec<Job>> {
        if self.detected {
            Ok(Vec::new())
        } else {
            Err(nothing_to_lint(tool, what))
        }
    }
}

/// A tool tangle can run.
pub struct Tool {
    pub name: &'static str,
    /// The rule id family its findings use: `eslint/`.
    pub family: &'static str,
    pub summary: &'static str,
    /// Plan its jobs from its `[external.<name>]` table.
    pub plan: fn(&Ctx<'_>, &toml::Table) -> Result<Vec<Job>>,
    /// The directories it covers, for its suppression directives.
    pub scope: fn(&toml::Table) -> Result<Vec<String>>,
    pub directives: &'static crate::directives::Directives,
}

pub const NATIVE: &[Tool] = &[
    Tool {
        name: "eslint",
        family: "eslint/",
        summary: "ESLint problems, under each root's eslint.config",
        plan: eslint,
        scope: roots_scope,
        directives: &crate::directives::ESLINT,
    },
    Tool {
        name: "tsc",
        family: "tsc/",
        summary: "TypeScript compiler errors, per tsconfig project",
        plan: tsc,
        scope: tsc_scope,
        directives: &crate::directives::TSC,
    },
];

pub(crate) fn options<T: DeserializeOwned>(tool: &str, table: &toml::Table) -> Result<T> {
    table.clone().try_into().map_err(|e| anyhow!("[external.{tool}]: {e}"))
}

pub(crate) fn here() -> Vec<String> {
    vec![".".into()]
}

pub(crate) fn roots_scope(table: &toml::Table) -> Result<Vec<String>> {
    // Every tool with `roots` takes only `roots` (plus tool-specific keys checked by `plan`).
    Ok(table
        .get("roots")
        .and_then(|r| r.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_else(here))
}

pub(crate) fn dir(root: &Path, tool: &str, rel: &str) -> Result<PathBuf> {
    let d = root.join(rel.trim_start_matches("./"));
    if !d.is_dir() {
        bail!("[external.{tool}] root {rel:?} is not a directory");
    }
    Ok(d)
}

pub(crate) fn label(tool: &str, root: &Path, cwd: &Path) -> String {
    let r = cwd.strip_prefix(root).unwrap_or(cwd).to_string_lossy();
    format!("{tool} in {}", if r.is_empty() { "." } else { &r })
}

pub(crate) fn job(
    tool: &'static str,
    root: &Path,
    cwd: PathBuf,
    found: Installed,
    args: &[&str],
    weight: u32,
    parse: fn(&Output<'_>) -> Result<Vec<Raw>>,
) -> Job {
    let mut all = found.prefix;
    all.extend(args.iter().map(|a| a.to_string()));
    Job {
        tool,
        label: label(tool, root, &cwd),
        cwd,
        program: found.program,
        args: all,
        weight,
        parse: std::sync::Arc::new(parse),
        warnings: false,
        env: Vec::new(),
        hermetic: false,
    }
}

/// A tool's path made project-relative: tools print absolute paths (sometimes through a
/// symlinked temp dir) or paths relative to where they ran.
pub fn project_path(printed: &str, cwd: &Path, root: &Path) -> PathBuf {
    let p = Path::new(printed);
    let abs = if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    for base in [
        root.to_path_buf(),
        root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
    ] {
        if let Ok(r) = abs.strip_prefix(&base) {
            return normalize(r);
        }
        if let Ok(canon) = abs.canonicalize()
            && let Ok(r) = canon.strip_prefix(&base)
        {
            return normalize(r);
        }
    }
    normalize(&abs)
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn accept(out: &Output<'_>, codes: &[i32], what: &str) -> Result<()> {
    match out.code {
        Some(c) if codes.contains(&c) => Ok(()),
        code => bail!(
            "{what} exited with {} (expected {codes:?}): {}",
            code.map(|c| c.to_string()).unwrap_or("a signal".into()),
            tail(out.stderr, out.stdout)
        ),
    }
}

/// The end of what a failed tool printed.
pub(crate) fn tail(stderr: &str, stdout: &str) -> String {
    let text = if stderr.trim().is_empty() { stdout } else { stderr };
    let lines: Vec<&str> = text.trim().lines().collect();
    let start = lines.len().saturating_sub(12);
    lines[start..].join("\n")
}

// ---- Biome ----

pub(crate) fn parse_biome(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "biome check")?;
    let json: serde_json::Value = serde_json::from_str(out.stdout.trim())
        .with_context(|| format!("biome printed no JSON report: {}", tail(out.stderr, out.stdout)))?;
    let s = &json["summary"];
    let checked = s["changed"].as_u64().unwrap_or(0) + s["unchanged"].as_u64().unwrap_or(0);
    if checked == 0 {
        bail!("biome checked no files: its configuration includes nothing under this root");
    }
    if s["diagnosticsNotPrinted"].as_u64().unwrap_or(0) > 0 {
        bail!("biome left diagnostics out of its report");
    }
    let mut raws = Vec::new();
    for d in json["diagnostics"].as_array().into_iter().flatten() {
        if !matches!(d["severity"].as_str(), Some("error" | "warning" | "fatal")) {
            continue;
        }
        let path = d["location"]["path"].as_str().unwrap_or_default();
        raws.push(Raw {
            code: d["category"].as_str().unwrap_or("unknown").to_string(),
            message: d["message"].as_str().unwrap_or_default().trim().to_string(),
            file: project_path(path, out.cwd, out.root),
            line: (d["location"]["start"]["line"].as_u64().unwrap_or(1) as u32).max(1),
            column: (d["location"]["start"]["column"].as_u64().unwrap_or(1) as u32).max(1),
            warning: d["severity"].as_str() == Some("warning"),
        });
    }
    Ok(raws)
}

// ---- ESLint ----

/// The directories git ignores under `root`, absolute; once per process.
pub(crate) fn ignored_dirs(root: &Path) -> &'static [PathBuf] {
    static DIRS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    DIRS.get_or_init(|| {
        let out = std::process::Command::new("git")
            .args([
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
            ])
            .current_dir(root)
            .output();
        let Ok(out) = out else { return Vec::new() };
        out.stdout
            .split(|b| *b == 0)
            .filter_map(|p| std::str::from_utf8(p).ok())
            .filter(|p| p.ends_with('/'))
            .map(|p| root.join(p.trim_end_matches('/')))
            .collect()
    })
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EslintOptions {
    #[serde(default = "eslint_here")]
    roots: Vec<EslintRoot>,
    /// ESLint's own result cache, as `expo lint` and most repositories run it. It keys on
    /// each file's content and the resolved config, so a cached result is never stale.
    #[serde(default = "yes")]
    cache: bool,
}

/// `"packages/web"`, or `{ dir = "packages/web", paths = ["src"], warnings = true }`: lint only
/// `paths` under the root (as `expo lint` lints `src`, `app` and `components`). Warnings count, as with
/// `--max-warnings 0`, unless `warnings = false`.
#[derive(Deserialize)]
#[serde(untagged)]
enum EslintRoot {
    Dir(String),
    Table(EslintRootTable),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EslintRootTable {
    dir: String,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default = "yes")]
    warnings: bool,
}

fn eslint_here() -> Vec<EslintRoot> {
    vec![EslintRoot::Dir(".".into())]
}

fn eslint(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let root = ctx.root;
    let o: EslintOptions = options("eslint", table)?;
    o.roots
        .iter()
        .map(|entry| {
            let (r, paths, warnings) = match entry {
                EslintRoot::Dir(d) => (d.as_str(), Vec::new(), true),
                EslintRoot::Table(t) => (t.dir.as_str(), t.paths.clone(), t.warnings),
            };
            let cwd = dir(root, "eslint", r)?;
            for p in &paths {
                if !cwd.join(p).exists() {
                    bail!("[external.eslint] root {r:?}: path {p:?} does not exist");
                }
            }
            // Not installed is the machine's state, not the repository's: it ends the run.
            let found = install::node(root, &cwd, "eslint", "eslint")
                .map_err(|e| e.context(Unavailable(format!("eslint cannot run in {r}"))))?;
            // No `--concurrency`: the pool already runs a job per core, and ESLint's own worker
            // threads on top of it oversubscribe the machine (seekless: 52 s alone with
            // `auto`, 58 s without, but 130 s with `auto` beside the other jobs).
            let mut args = vec!["--format".to_string(), "json".into(), "--no-warn-ignored".into()];
            if o.cache {
                // Beside the install, one file per root: `node_modules/.cache/tangle/`.
                let modules = found.program.parent().and_then(Path::parent).unwrap_or(root);
                let dir = modules.join(".cache").join("tangle");
                std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
                let slug = match r.trim_start_matches("./").trim_matches('/') {
                    "" | "." => "root".to_string(),
                    p => p.replace(['/', '\\'], "-"),
                };
                args.extend([
                    "--cache".into(),
                    "--cache-strategy".into(),
                    "content".into(),
                    "--cache-location".into(),
                    dir.join(format!("eslint-{slug}.cache")).to_string_lossy().into_owned(),
                ]);
            }
            // Lint what git sees: an ignored directory (a nested worktree, a build output) is
            // not part of the repository, though ESLint would walk into it.
            for d in ignored_dirs(root) {
                if let Ok(under) = d.strip_prefix(&cwd) {
                    args.push(format!(
                        "--ignore-pattern={}/",
                        under.to_string_lossy().replace('\\', "/")
                    ));
                }
            }
            // A detected root leaves a nested one to its own config.
            if ctx.detected {
                let nested = o.roots.iter().filter_map(|other| match other {
                    EslintRoot::Dir(d) if d != r => dir(root, "eslint", d).ok(),
                    _ => None,
                });
                args.extend(nested.filter_map(|d| {
                    let under = d.strip_prefix(&cwd).ok()?;
                    Some(format!("--ignore-pattern={}/", slash(under)))
                }));
            }
            if paths.is_empty() {
                args.push(".".into());
            } else {
                args.extend(paths);
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            Ok(Job {
                warnings,
                ..job("eslint", root, cwd, found, &args, 100, parse_eslint)
            })
        })
        .collect()
}

fn parse_eslint(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "eslint")?;
    let json: serde_json::Value = serde_json::from_str(out.stdout.trim())
        .with_context(|| format!("eslint printed no JSON report: {}", tail(out.stderr, out.stdout)))?;
    let files = json
        .as_array()
        .ok_or_else(|| anyhow!("eslint's report is not a list"))?;
    if files.is_empty() {
        bail!("eslint linted no files: its configuration matches nothing under this root");
    }
    let mut raws = Vec::new();
    for f in files {
        let file = project_path(f["filePath"].as_str().unwrap_or_default(), out.cwd, out.root);
        for m in f["messages"].as_array().into_iter().flatten() {
            let code = match m["ruleId"].as_str() {
                Some(r) => r.to_string(),
                None if m["fatal"].as_bool() == Some(true) => "parse".to_string(),
                None => "eslint".to_string(),
            };
            raws.push(Raw {
                code,
                message: m["message"].as_str().unwrap_or_default().trim().to_string(),
                file: file.clone(),
                line: (m["line"].as_u64().unwrap_or(1) as u32).max(1),
                column: (m["column"].as_u64().unwrap_or(1) as u32).max(1),
                warning: m["severity"].as_u64() == Some(1),
            });
        }
    }
    Ok(raws)
}

// ---- tsc ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Projects {
    projects: Vec<String>,
}

fn tsc(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let root = ctx.root;
    let o: Projects = options("tsc", table)?;
    if o.projects.is_empty() {
        bail!("[external.tsc] needs at least one tsconfig in `projects`");
    }
    o.projects
        .iter()
        .map(|p| {
            let file = root.join(p.trim_start_matches("./"));
            if !file.is_file() {
                bail!("[external.tsc] project {p:?} is not a file");
            }
            let cwd = file.parent().expect("a file has a parent").to_path_buf();
            let found = install::node(root, &cwd, "tsc", "typescript")?;
            let name = file.file_name().expect("a file name").to_string_lossy().to_string();
            let mut args = vec!["--noEmit", "--pretty", "false", "-p", &name];
            // After `-p`, so each overrides the same key in the tsconfig.
            for (flag, value, _) in TSC_STRICT {
                args.push(flag);
                args.extend(value);
            }
            let mut j = job("tsc", root, cwd, found, &args, 60, parse_tsc);
            j.label = format!("tsc -p {p}");
            Ok(j)
        })
        .collect()
}

/// The flags tangle passes tsc, with a value where the flag is not simply turned on, and the
/// TypeScript version that introduced it. Every member of the `--strict` family is passed
/// explicitly, so a tsconfig that sets one false is still overridden. Flags that change emit or
/// module semantics are not forced.
pub const TSC_STRICT: &[(&str, Option<&str>, &str)] = &[
    ("--strict", None, "2.3"),
    ("--noImplicitAny", None, "1.0"),
    ("--strictNullChecks", None, "2.0"),
    ("--strictFunctionTypes", None, "2.6"),
    ("--strictBindCallApply", None, "3.2"),
    ("--strictPropertyInitialization", None, "2.7"),
    ("--strictBuiltinIteratorReturn", None, "5.6"),
    ("--noImplicitThis", None, "2.0"),
    ("--useUnknownInCatchVariables", None, "4.4"),
    ("--alwaysStrict", None, "2.1"),
    ("--noUncheckedIndexedAccess", None, "4.1"),
    ("--exactOptionalPropertyTypes", None, "4.4"),
    ("--noImplicitOverride", None, "4.3"),
    ("--noImplicitReturns", None, "1.8"),
    ("--noFallthroughCasesInSwitch", None, "1.8"),
    ("--noPropertyAccessFromIndexSignature", None, "4.2"),
    ("--noUnusedLocals", None, "2.0"),
    ("--noUnusedParameters", None, "2.0"),
    ("--allowUnreachableCode", Some("false"), "1.8"),
    ("--allowUnusedLabels", Some("false"), "1.8"),
    ("--forceConsistentCasingInFileNames", None, "1.8"),
];

/// tsc's error for a flag it does not know, as a run error naming the version tangle needs.
fn unknown_flag(code: &str, message: &str) -> Option<String> {
    if !matches!(code, "TS5023" | "TS5025") {
        return None;
    }
    // The first quoted token is the unknown option (a did-you-mean suggestion follows it). Only the
    // `--` form is tangle's: a bare name is a tsconfig key the repository set itself.
    let option = message.split('\'').nth(1)?;
    TSC_STRICT
        .iter()
        .find(|(flag, _, _)| *flag == option)
        .map(|(flag, _, since)| {
            format!(
                "this project's TypeScript does not know `{flag}`, which tangle passes to hold the strict profile: it needs TypeScript {since} or later (README, \"Upgrading to 2.0\")"
            )
        })
}

fn tsc_scope(table: &toml::Table) -> Result<Vec<String>> {
    let o: Projects = options("tsc", table)?;
    Ok(o.projects
        .iter()
        .map(|p| {
            Path::new(p.trim_start_matches("./"))
                .parent()
                .map(|d| d.to_string_lossy().to_string())
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| ".".into())
        })
        .collect())
}

static TSC_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?)\((\d+),(\d+)\): error (TS\d+): (.*)$").expect("regex"));
static TSC_GLOBAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^error (TS\d+): (.*)$").expect("regex"));

fn parse_tsc(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1, 2], "tsc")?;
    let mut raws = Vec::new();
    for line in out.stdout.lines() {
        if let Some(c) = TSC_LINE.captures(line) {
            raws.push(Raw {
                code: c[4].to_string(),
                message: c[5].trim().to_string(),
                file: project_path(&c[1], out.cwd, out.root),
                line: c[2].parse().unwrap_or(1),
                column: c[3].parse().unwrap_or(1),
                warning: false,
            });
        } else if let Some(c) = TSC_GLOBAL.captures(line) {
            // A configuration error: tsc checked nothing.
            if let Some(why) = unknown_flag(&c[1], &c[2]) {
                bail!("{why}");
            }
            bail!("tsc could not check the project: {} {}", &c[1], &c[2]);
        }
    }
    if out.code != Some(0) && raws.is_empty() {
        bail!(
            "tsc failed without reporting an error: {}",
            tail(out.stderr, out.stdout)
        );
    }
    Ok(raws)
}

// ---- Ruff ----

fn no_python(out: &Output<'_>) -> Result<()> {
    if out.stderr.contains("No Python files found") {
        bail!("ruff found no Python files under this root");
    }
    Ok(())
}

pub(crate) fn parse_ruff(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "ruff check")?;
    no_python(out)?;
    let json: serde_json::Value = serde_json::from_str(out.stdout.trim())
        .with_context(|| format!("ruff printed no JSON report: {}", tail(out.stderr, out.stdout)))?;
    Ok(json
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| Raw {
            code: d["code"].as_str().unwrap_or("syntax").to_string(),
            message: d["message"].as_str().unwrap_or_default().trim().to_string(),
            file: project_path(d["filename"].as_str().unwrap_or_default(), out.cwd, out.root),
            line: (d["location"]["row"].as_u64().unwrap_or(1) as u32).max(1),
            column: (d["location"]["column"].as_u64().unwrap_or(1) as u32).max(1),
            warning: false,
        })
        .collect())
}

pub(crate) fn parse_ruff_format(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "ruff format --check")?;
    no_python(out)?;
    // Ruff 0.17 prints `unformatted: File would be reformatted` then ` --> path:line:col` at the
    // first change; earlier releases print `Would reformat: path`.
    let mut raws = Vec::new();
    let mut unformatted = false;
    for line in out.stdout.lines() {
        let at = if let Some(p) = line.strip_prefix("Would reformat: ") {
            Some((p.trim(), 1))
        } else if unformatted && let Some(loc) = line.trim_start().strip_prefix("--> ") {
            let mut parts = loc.trim().rsplitn(3, ':');
            let (_col, line_no, file) = (parts.next(), parts.next(), parts.next());
            match (file, line_no.and_then(|l| l.parse().ok())) {
                (Some(file), Some(n)) => Some((file, n)),
                _ => Some((loc.trim(), 1)),
            }
        } else {
            None
        };
        unformatted = line.starts_with("unformatted:");
        if let Some((file, line)) = at {
            raws.push(Raw {
                code: "format".into(),
                message: "ruff format would change this file".into(),
                file: project_path(file, out.cwd, out.root),
                line,
                column: 1,
                warning: false,
            });
        }
    }
    Ok(raws)
}

// ---- ty ----

pub(crate) fn parse_ty(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "ty check")?;
    let json: serde_json::Value = serde_json::from_str(out.stdout.trim())
        .with_context(|| format!("ty printed no JSON report: {}", tail(out.stderr, out.stdout)))?;
    Ok(json
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let check = d["check_name"].as_str().unwrap_or("ty").to_string();
            let description = d["description"].as_str().unwrap_or_default();
            let message = description
                .strip_prefix(&format!("{check}: "))
                .unwrap_or(description)
                .trim()
                .to_string();
            let begin = &d["location"]["positions"]["begin"];
            Raw {
                code: check,
                message,
                file: project_path(d["location"]["path"].as_str().unwrap_or_default(), out.cwd, out.root),
                line: (begin["line"].as_u64().unwrap_or(1) as u32).max(1),
                column: (begin["column"].as_u64().unwrap_or(1) as u32).max(1),
                warning: false,
            }
        })
        .collect())
}

// ---- rustfmt and clippy (planned in rust.rs) ----

static RUSTFMT_DIFF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Diff in (.+?)(?::(\d+):| at line (\d+):)\s*$").expect("regex"));

pub(crate) fn parse_rustfmt(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "cargo fmt --check")?;
    let raws: Vec<Raw> = out
        .stdout
        .lines()
        .filter_map(|l| RUSTFMT_DIFF.captures(l))
        .map(|c| Raw {
            code: "format".into(),
            message: "rustfmt would change this code".into(),
            file: project_path(&c[1], out.cwd, out.root),
            line: c.get(2).or(c.get(3)).and_then(|m| m.as_str().parse().ok()).unwrap_or(1),
            column: 1,
            warning: false,
        })
        .collect();
    if out.code == Some(1) && raws.is_empty() {
        bail!(
            "cargo fmt --check failed without a diff: {}",
            tail(out.stderr, out.stdout)
        );
    }
    Ok(raws)
}

pub(crate) fn parse_clippy(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 101], "cargo clippy")?;
    let mut raws = Vec::new();
    let mut errors = false;
    for line in out.stdout.lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if msg["reason"] != "compiler-message" {
            continue;
        }
        let m = &msg["message"];
        match m["level"].as_str() {
            Some("error") => errors = true,
            Some("warning") => {}
            _ => continue,
        }
        let Some(span) = m["spans"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["is_primary"] == true))
        else {
            continue;
        };
        let code = m["code"]["code"].as_str().unwrap_or("error");
        raws.push(Raw {
            code: code.strip_prefix("clippy::").unwrap_or(code).to_string(),
            message: m["message"].as_str().unwrap_or_default().trim().to_string(),
            file: project_path(span["file_name"].as_str().unwrap_or_default(), out.cwd, out.root),
            line: (span["line_start"].as_u64().unwrap_or(1) as u32).max(1),
            column: (span["column_start"].as_u64().unwrap_or(1) as u32).max(1),
            warning: false,
        });
    }
    // Lints run as warnings, so a failure without a compile error is a build that did not run (a
    // build script, a proc macro): the crates past it went unchecked.
    if out.code == Some(101) && !errors {
        bail!(
            "cargo clippy failed without a compile error, so some crates went unchecked: {}",
            tail(out.stderr, out.stdout)
        );
    }
    // A diagnostic can be reported once per target that compiles the file.
    raws.sort_by(|a, b| (&a.file, a.line, a.column, &a.code).cmp(&(&b.file, b.line, b.column, &b.code)));
    raws.dedup();
    Ok(raws)
}

// ---- helpers the outside tools share ----

pub(crate) fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// The workspace files a predicate routes to a tool, project-relative and sorted.
pub(crate) fn routed(ctx: &Ctx<'_>, pred: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut out: Vec<String> = ctx.files.iter().filter(|f| pred(f)).map(|f| slash(f)).collect();
    out.sort();
    out
}

pub(crate) fn nothing_to_lint(tool: &str, what: &str) -> anyhow::Error {
    anyhow!("[external.{tool}] is configured but the repository has no {what} for it to lint")
}

pub(crate) fn outside_job(
    tool: &'static str,
    label: String,
    ctx: &Ctx<'_>,
    program: PathBuf,
    args: Vec<String>,
    weight: u32,
    parse: Parser,
) -> Job {
    Job {
        tool,
        label,
        cwd: ctx.root.to_path_buf(),
        program,
        args,
        weight,
        parse,
        warnings: true,
        env: Vec::new(),
        hermetic: true,
    }
}

pub(crate) fn write(path: &Path, text: &str) -> Result<String> {
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(path.to_string_lossy().into_owned())
}

pub(crate) fn json(out: &Output<'_>, what: &str) -> Result<serde_json::Value> {
    serde_json::from_str(out.stdout.trim())
        .with_context(|| format!("{what} printed no JSON report: {}", tail(out.stderr, out.stdout)))
}

pub(crate) fn raw(code: impl Into<String>, message: impl Into<String>, file: PathBuf, line: u64, column: u64) -> Raw {
    Raw {
        code: code.into(),
        message: message.into(),
        file,
        line: (line as u32).max(1),
        column: (column as u32).max(1),
        warning: false,
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_unknown_strict_flag_names_the_typescript_it_needs() {
        let why = unknown_flag("TS5023", "Unknown compiler option '--strictBuiltinIteratorReturn'.").unwrap();
        assert!(why.contains("TypeScript 5.6 or later"), "{why}");
        assert!(unknown_flag("TS5023", "Unknown compiler option '--fooBar'.").is_none());
        assert!(unknown_flag("TS2322", "Unknown compiler option '--strict'.").is_none());
        // The suggestion is not the unknown option, and a tsconfig key is the repository's.
        let why = unknown_flag(
            "TS5025",
            "Unknown compiler option '--strictBuiltinIteratorReturn'. Did you mean '--strictBindCallApply'?",
        )
        .unwrap();
        assert!(
            why.contains("`--strictBuiltinIteratorReturn`") && why.contains("5.6"),
            "{why}"
        );
        assert!(unknown_flag("TS5023", "Unknown compiler option 'strictBuiltinIteratorReturn'.").is_none());
        // Every strict-family member is passed, not only `--strict`.
        let flags: Vec<&str> = TSC_STRICT.iter().map(|(f, _, _)| *f).collect();
        for member in ["--strictNullChecks", "--noImplicitAny", "--useUnknownInCatchVariables"] {
            assert!(flags.contains(&member), "{member}");
        }
    }
    use super::*;

    fn out<'a>(code: i32, stdout: &'a str, stderr: &'a str, root: &'a Path) -> Output<'a> {
        Output {
            code: Some(code),
            stdout,
            stderr,
            cwd: root,
            root,
        }
    }

    #[test]
    fn parsers_read_each_tool() {
        let root = Path::new("/repo");
        let biome = r#"{"summary":{"changed":0,"unchanged":3,"diagnosticsNotPrinted":0},"diagnostics":[
            {"severity":"error","message":"Using == may be unsafe.","category":"lint/suspicious/noDoubleEquals","location":{"path":"a.js","start":{"line":2,"column":11}}},
            {"severity":"error","message":"Formatter would have printed the following content:","category":"format","location":{"path":"a.js","start":{"line":0,"column":0}}},
            {"severity":"information","message":"fyi","category":"lint/x","location":{"path":"a.js","start":{"line":1,"column":1}}}]}"#;
        let r = parse_biome(&out(1, biome, "", root)).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].code.as_str(), r[0].line), ("lint/suspicious/noDoubleEquals", 2));
        assert_eq!((r[1].code.as_str(), r[1].line), ("format", 1));
        let none = r#"{"summary":{"changed":0,"unchanged":0},"diagnostics":[]}"#;
        assert!(
            parse_biome(&out(0, none, "", root))
                .unwrap_err()
                .to_string()
                .contains("checked no files")
        );

        let eslint = r#"[{"filePath":"/repo/src/a.ts","messages":[{"ruleId":"no-console","severity":2,"message":"Unexpected console.","line":3,"column":1},{"ruleId":null,"fatal":true,"severity":2,"message":"Parsing error","line":9,"column":2}]}]"#;
        let r = parse_eslint(&out(1, eslint, "", root)).unwrap();
        assert_eq!(r[0].file, Path::new("src/a.ts"));
        assert_eq!(r[1].code, "parse");
        assert!(parse_eslint(&out(0, "[]", "", root)).is_err());
        assert!(parse_eslint(&out(2, "", "Oops! Something went wrong", root)).is_err());

        let tsc = "src/a.ts(1,7): error TS2322: Type 'string' is not assignable to type 'number'.\n  continuation\n";
        let r = parse_tsc(&out(2, tsc, "", root)).unwrap();
        assert_eq!((r[0].code.as_str(), r[0].line, r[0].column), ("TS2322", 1, 7));
        assert!(
            parse_tsc(&out(
                1,
                "error TS5058: The specified path does not exist: 'x'.\n",
                "",
                root
            ))
            .is_err()
        );

        let ruff = r#"[{"code":"F401","message":"`os` imported but unused","filename":"/repo/svc/b.py","location":{"row":1,"column":8}}]"#;
        assert_eq!(
            parse_ruff(&out(1, ruff, "", root)).unwrap()[0].file,
            Path::new("svc/b.py")
        );
        let fmt = parse_ruff_format(&out(
            1,
            "Would reformat: svc/b.py\n1 file would be reformatted\n",
            "",
            root,
        ))
        .unwrap();
        assert_eq!(fmt[0].file, Path::new("svc/b.py"));
        let fmt = parse_ruff_format(&out(
            1,
            "unformatted: File would be reformatted\n --> q/double.py:3:5\n  |\n  - X = \"a\"\n3 + X = 'a'\n  |\n1 file would be reformatted\n",
            "",
            root,
        ))
        .unwrap();
        assert_eq!((fmt[0].file.as_path(), fmt[0].line), (Path::new("q/double.py"), 3));
        assert!(
            parse_ruff(&out(
                0,
                "[]",
                "warning: No Python files found under the given path(s)",
                root
            ))
            .is_err()
        );

        let ty = r#"[{"check_name":"invalid-return-type","description":"invalid-return-type: Return type does not match","location":{"path":"d.py","positions":{"begin":{"line":2,"column":12}}}}]"#;
        let r = parse_ty(&out(1, ty, "", root)).unwrap();
        assert_eq!((r[0].message.as_str(), r[0].line), ("Return type does not match", 2));

        let fmt = parse_rustfmt(&out(
            1,
            "Diff in /repo/src/lib.rs:12:\n-x\n+y\nDiff in /repo/src/main.rs at line 3:\n",
            "",
            root,
        ))
        .unwrap();
        assert_eq!(fmt.iter().map(|r| r.line).collect::<Vec<_>>(), [12, 3]);

        let clippy = concat!(
            r#"{"reason":"compiler-message","message":{"level":"error","message":"this could be simplified","code":{"code":"clippy::needless_return"},"spans":[{"is_primary":true,"file_name":"src/lib.rs","line_start":4,"column_start":5}]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"level":"error","message":"aborting due to 1 previous error","code":null,"spans":[]}}"#,
            "\n",
            r#"{"reason":"build-finished","success":false}"#
        );
        let r = parse_clippy(&out(101, clippy, "", root)).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].code.as_str(), r[0].line), ("needless_return", 4));
        assert!(parse_clippy(&out(101, "", "error: could not compile", root)).is_err());
    }
}
