//! External rules: tools tangle runs and reads, each detected from the files it lints
//! ([`detect`]) or enabled by an `[external.<tool>]` section.
//!
//! - **Native linters** (Biome, ESLint, tsc, Ruff, ty, rustfmt, clippy) run from the
//!   repository's own install, at the version its lockfile records ([`tools`]).
//! - **oxlint** adds the type-aware TypeScript rules, from tangle's catalog ([`oxlint`]).
//! - **Outside linters** (actionlint, zizmor, shellcheck, hadolint, tflint, checkov,
//!   kube-linter, kubeconform, osv-scanner, trufflehog) are fetched at tangle's pinned
//!   versions and checked by sha256 ([`catalog`], [`outside`]); `[external.kustomize]` renders
//!   the cluster they lint ([`kustomize`]).
//!
//! ```toml
//! [external.eslint]
//! roots = [".", "packages/frontend"]   # one run per root, under that root's eslint.config
//!
//! [external.actionlint]
//! runner-labels = ["ubuntu-8-core"]
//!
//! [external.kustomize]
//! under = ["infra/k8s"]
//!
//! [external.kubeconform]
//! kubernetes-version = "1.36.0"
//! ```
//!
//! Every job runs in one pool, `--jobs` wide. A finding's rule id is `<tool>/<check>`
//! (`eslint/no-console`, `shellcheck/SC2086`, `kube-linter/latest-tag`), so it takes
//! exemptions and baseline entries like any other. A missing install, a version the lockfile
//! does not record, a tool that evaluated nothing or exited outside its documented codes:
//! each is a run error. An outside tool nobody configured is the exception: what it could not
//! evaluate is one `<tool>/not-evaluated` finding, a kustomization that does not build is a
//! `kustomize/build` finding, and the other tools still run ([`External::unjudged`] keeps the
//! exemptions and baseline entries of what did not). `external-coverage` holds every file a
//! catalog tool lints to an enabled one, and names the facts a tool still needs.

pub mod biome;
pub mod catalog;
pub mod detect;
pub mod dictated;
pub mod directives;
mod expo;
pub mod format;
pub mod import;
pub mod install;
pub mod kustomize;
pub mod outside;
pub mod owned;
pub mod oxlint;
mod paths;
pub mod ruff;
mod ruff_rules;
pub mod rust;
pub mod selection;
pub mod squawk;
pub mod sync;
pub mod tools;
mod tsconfig;
pub mod ty;

use anyhow::{Context as _, Result, bail};
use catalog::Unavailable;
use owned::NOT_EVALUATED;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use tangle_core::{Config, Finding, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint};
use tools::{Job, NATIVE, Output, Raw, Tool};

/// The configured tools.
pub struct External {
    /// The tools this run executes (`--only` may narrow them).
    tools: Vec<(&'static Tool, toml::Table)>,
    /// Every configured tool: what `external-coverage` counts as enabled.
    configured: Vec<(&'static Tool, toml::Table)>,
    kustomize: Option<toml::Table>,
    /// The outside tools that run with no section of their own, each with the first file it was
    /// detected from: what they cannot evaluate is a finding, not a run error.
    detected: BTreeMap<String, PathBuf>,
    /// The tools with something to lint that need a fact first.
    missing: Vec<(&'static str, PathBuf)>,
    /// Whether `--only` names `kustomize/build` itself.
    build: bool,
    /// Whether `external-coverage` runs (`--only` may leave it out).
    coverage: bool,
    /// Whether `external-config` runs: a tool tangle owns is enabled and `--only` keeps it.
    owned_config: bool,
    /// The config with detection applied, for the tools tangle owns: its excludes and
    /// exemptions go into their configs.
    config: Config,
    /// The tools `enabled = false` names, cited or not.
    disabled: Vec<detect::Disabled>,
    /// Why `[external.ruff] only` does not apply: its reason cites no record.
    uncited_only: Option<String>,
    /// The tsc projects oxlint is not run on, each with why.
    skipped: Vec<(String, String)>,
    jobs: usize,
}

pub const CONFIG: RuleInfo = RuleInfo {
    id: "external-config",
    summary: "no lint-config file or repository install of a tool tangle owns disagrees with what tangle runs",
    default_severity: Severity::Error,
    options: &[],
};

pub const COVERAGE: RuleInfo = RuleInfo {
    id: "external-coverage",
    summary: "every file a catalog tool lints goes to an enabled tool, and every manifest beside a kustomization is rendered",
    default_severity: Severity::Error,
    options: &[],
};

pub const BUILD: RuleInfo = RuleInfo {
    id: "kustomize/build",
    summary: "every kustomization tangle detects can be built, so the Kubernetes linters can read it",
    default_severity: Severity::Error,
    options: &[],
};

/// What reads the rendered cluster, as rule-id prefixes: unchecked when it cannot be built.
const CLUSTER_CHECKS: [&str; 5] = [
    "kube-linter/",
    "kubeconform/",
    "checkov/CKV_K8S_",
    "checkov/CKV2_K8S_",
    // Its orphan-manifest findings; the rule has one id.
    COVERAGE.id,
];

/// The catalog tools a project needs fetched: every enabled outside tool, detected or
/// configured, plus the tools those run (actionlint runs shellcheck on `run:` blocks, and oxlint
/// runs tsgolint).
///
/// # Errors
///
/// When an `[external.<tool>]` section's `enabled` or `reason` is malformed.
pub fn fetched_tools(config: &Config, root: &Path, files: &[PathBuf]) -> Result<Vec<String>> {
    let catalog = catalog::catalog();
    let config = detect::resolve(config, root, files)?.config;
    let mut out: Vec<String> = config
        .external
        .keys()
        .filter(|k| catalog.tools.contains_key(k.as_str()))
        .cloned()
        .collect();
    for (tool, runs) in [("actionlint", "shellcheck"), ("oxlint", "tsgolint")] {
        if out.iter().any(|t| t == tool) && !out.iter().any(|t| t == runs) {
            out.push(runs.into());
        }
    }
    out.sort();
    Ok(out)
}

/// What `only` selects, for the one tool that takes it.
fn selection(tool: &Tool, table: &toml::Table) -> Option<selection::Selection> {
    // The table's scope was read when the tool was configured, so `only` is valid.
    (tool.name == "ruff")
        .then(|| selection::Selection::read(table).ok().flatten())
        .flatten()
}

fn tool_named(name: &str) -> Option<&'static Tool> {
    NATIVE
        .iter()
        .chain(sync::OWNED_TOOLS)
        .chain(outside::OUTSIDE)
        .find(|t| t.name == name)
}

/// The tools detection over `files` (root-relative) and the `[external.<name>]` sections
/// enable. `jobs` is the pool width; `only` (the `--only` list, empty for everything) keeps the
/// tools it names, by tool name, rule family or `external`, so an unselected tool is never
/// fetched or run.
pub fn from_config(config: &Config, root: &Path, files: &[PathBuf], jobs: usize, only: &[String]) -> Result<External> {
    let detect::Resolved {
        config,
        disabled,
        uncited_only,
        detected,
        missing,
        skipped,
    } = detect::resolve(config, root, files)?;
    let config = &config;
    let wanted =
        |names: &[&str]| only.is_empty() || only.iter().any(|o| o == "external" || names.contains(&o.as_str()));
    let mut tools = Vec::new();
    let mut configured = Vec::new();
    let mut kustomize = None;
    let names = disabled.iter().map(|d| d.tool.as_str());
    for name in config.external.keys().map(String::as_str).chain(names) {
        if name != "kustomize" && tool_named(name).is_none() {
            let mut known: Vec<&str> = NATIVE
                .iter()
                .chain(sync::OWNED_TOOLS)
                .chain(outside::OUTSIDE)
                .map(|t| t.name)
                .collect();
            known.push("kustomize");
            known.sort_unstable();
            bail!("[external.{name}]: unknown tool (known: {})", known.join(", "));
        }
    }
    for (name, table) in &config.external {
        if name == "kustomize" {
            kustomize::options(table)?;
            kustomize = Some(table.clone());
            continue;
        }
        let Some(tool) = tool_named(name) else {
            unreachable!("every name was checked above");
        };
        // Reading the scope validates the table's shape before anything runs.
        (tool.scope)(table)?;
        configured.push((tool, table.clone()));
        if wanted(&[tool.name, tool.family]) || only.iter().any(|o| o.starts_with(tool.family)) {
            tools.push((tool, table.clone()));
        }
    }
    let any = !config.external.is_empty() || !missing.is_empty();
    Ok(External {
        tools,
        configured,
        kustomize,
        detected,
        missing,
        build: only.iter().any(|o| o == BUILD.id),
        coverage: any && wanted(&[COVERAGE.id]),
        owned_config: sync::OWNED.iter().any(|t| config.external.contains_key(*t)) && wanted(&[CONFIG.id]),
        config: config.clone(),
        disabled,
        uncited_only,
        skipped: if wanted(&["oxlint", "oxlint/"]) {
            skipped
        } else {
            Vec::new()
        },
        jobs: jobs.max(1),
    })
}

impl Rule for External {
    fn rules(&self) -> Vec<RuleInfo> {
        let mut infos: Vec<RuleInfo> = self
            .tools
            .iter()
            .map(|(t, _)| RuleInfo {
                id: t.family,
                summary: t.summary,
                default_severity: Severity::Error,
                options: &[],
            })
            .collect();
        if self.coverage {
            infos.push(COVERAGE);
        }
        if self.owned_config {
            infos.push(CONFIG);
        }
        if self.kustomize.is_some() {
            infos.push(BUILD);
        }
        infos
    }

    fn notes(&self) -> Vec<String> {
        let narrowed = self.tools.iter().filter_map(|(t, table)| selection(t, table));
        let ruff = narrowed.map(|s| {
            let (on, all) = s.count();
            format!("ruff: {on} of {all} rules on ([external.ruff] only)")
        });
        // One note per reason, naming every project it holds for.
        let mut left_out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (project, why) in &self.skipped {
            left_out.entry(why).or_default().push(project);
        }
        let oxlint = left_out
            .into_iter()
            .map(|(why, projects)| format!("oxlint: left out {}: {why}", projects.join(", ")));
        ruff.chain(oxlint).collect()
    }

    fn left_out(&self) -> Vec<&'static str> {
        let ran = self.tools.iter().any(|(t, _)| t.name == "oxlint");
        (!ran && !self.skipped.is_empty())
            .then_some("oxlint")
            .into_iter()
            .collect()
    }

    fn unjudged(&self, findings: &[Finding]) -> Vec<String> {
        let mut out: Vec<String> = findings
            .iter()
            .flat_map(|f| {
                let failed = f.rule_id.strip_suffix(NOT_EVALUATED).filter(|p| p.ends_with('/'));
                let cluster = (f.rule_id == BUILD.id).then_some(CLUSTER_CHECKS);
                failed.into_iter().chain(cluster.into_iter().flatten())
            })
            .map(str::to_string)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn check(&self, ws: &Workspace<'_>, _ctx: &RuleContext<'_>) -> Result<Vec<Finding>> {
        let root = ws.root();
        let scratch = Scratch::new()?;
        let (k8s, mut findings) = self.cluster(ws, &scratch.0)?;
        let mut failures = Failures::new();
        let mut jobs = self.plan(ws, &scratch.0, k8s.as_ref(), !findings.is_empty(), &mut failures)?;
        jobs.sort_by_key(|j| std::cmp::Reverse(j.weight));
        // A project can include files outside its own directory.
        let handed: HashSet<PathBuf> = jobs
            .iter()
            .filter(|j| j.tool == "oxlint")
            .flat_map(|j| j.args.iter().map(PathBuf::from))
            .collect();
        // The directive scan reads every file a tool lints: it runs while the tools do.
        let (done, uncited) = std::thread::scope(|scope| {
            let scan = scope.spawn(|| self.uncited_directives(ws, &handed));
            let done = run_pool(jobs, root, self.jobs);
            (done, scan.join().expect("the directive scan does not panic"))
        });
        let raws = self.outcome(done, ws.files(), &mut failures)?;
        findings.extend(
            failures
                .iter()
                .filter_map(|(tool, whys)| Some(not_evaluated(tool, self.detected.get(*tool)?, whys))),
        );
        // A tool may report a file outside the repository's own tree (one it reached through
        // a symlink or an ignored directory): tangle checks only the workspace.
        let known: HashSet<&Path> = ws.files().iter().map(PathBuf::as_path).collect();
        // Overlapping runs (two tsconfigs that both include `src/`) report one problem twice.
        let mut seen = HashSet::new();
        let reported = raws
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
            .map(|(tool, raw)| finding(tool, raw));
        findings.extend(reported);
        findings.extend(uncited?);
        findings.extend(self.uncited_switches(ws));
        if self.owned_config {
            findings.extend(self.owned_config(ws)?);
        }
        if self.coverage {
            findings.extend(self.coverage(ws, k8s.as_ref()));
        }
        Ok(findings)
    }
}

impl External {
    /// Render the cluster when something selected reads it. A detected kustomization that does
    /// not build gives findings and no cluster; a configured one ends the run.
    fn cluster(&self, ws: &Workspace<'_>, scratch: &Path) -> Result<(Option<kustomize::Rendered>, Vec<Finding>)> {
        let reads = |t: &Tool| ["kube-linter", "kubeconform", "checkov"].contains(&t.name);
        let needed = self.coverage || self.build || self.tools.iter().any(|(t, _)| reads(t));
        let Some(table) = self.kustomize.as_ref().filter(|_| needed) else {
            return Ok((None, Vec::new()));
        };
        match kustomize::render(ws.root(), ws.files(), table, scratch)? {
            Ok(rendered) => Ok((Some(rendered), Vec::new())),
            Err(broken) if self.detected.contains_key("kustomize") => {
                Ok((None, broken.iter().map(build_finding).collect()))
            }
            Err(broken) => {
                let why: Vec<String> = broken.iter().map(|b| format!("{:#}", b.error)).collect();
                bail!("{}", why.join("\n"))
            }
        }
    }

    /// Every tool's jobs. What a detected tool's planner cannot read goes into `failures`.
    fn plan(
        &self,
        ws: &Workspace<'_>,
        scratch: &Path,
        k8s: Option<&kustomize::Rendered>,
        k8s_broken: bool,
        failures: &mut Failures,
    ) -> Result<Vec<Job>> {
        let mut jobs = Vec::new();
        for (tool, table) in &self.tools {
            let ctx = tools::Ctx {
                root: ws.root(),
                files: ws.files(),
                scratch,
                k8s,
                exclude: &self.config.exclude,
                tsc: self.config.external.contains_key("tsc"),
                detected: self.detected.contains_key(tool.name),
                k8s_broken,
                unread: std::cell::RefCell::default(),
            };
            match (tool.plan)(&ctx, table) {
                Ok(planned) => jobs.extend(planned),
                Err(e) if e.is::<Unavailable>() => return Err(e),
                Err(e) => ctx.unreadable(e)?,
            }
            let unread = ctx.unread.into_inner();
            if !unread.is_empty() {
                failures.entry(tool.name).or_default().extend(unread);
            }
        }
        Ok(jobs)
    }

    /// What the finished jobs reported. A detected tool's failure goes into `failures`; any other
    /// ends the run.
    fn outcome(&self, done: Vec<Done>, files: &[PathBuf], failures: &mut Failures) -> Result<Reported> {
        let mut raws = Vec::new();
        let mut ended = Vec::new();
        for d in done {
            match d.result {
                Ok(found) => raws.extend(found),
                Err(e) if self.detected.contains_key(d.tool) && !e.is::<Unavailable>() => {
                    ended.push((d.tool, format!("{e:#}{}", handed(&d.args, files))));
                }
                Err(e) => return Err(e),
            }
        }
        // Jobs finish in any order; the message must not depend on it.
        ended.sort();
        for (tool, why) in ended {
            failures.entry(tool).or_default().push(why);
        }
        Ok(raws)
    }

    /// Whether `name` runs, or a cited `enabled = false` switched it off: either way its files
    /// are accounted for.
    fn enabled(&self, name: &str) -> bool {
        self.configured.iter().any(|(t, _)| t.name == name) || self.cited_off(name)
    }

    fn cited_off(&self, name: &str) -> bool {
        self.disabled.iter().any(|d| d.tool == name && d.problem.is_none())
    }

    /// Whether checkov runs `framework`: every framework unless `frameworks` narrows it.
    fn checkov_runs(&self, framework: &str) -> bool {
        self.configured.iter().any(|(t, table)| {
            t.name == "checkov"
                && table
                    .get("frameworks")
                    .and_then(|f| f.as_array())
                    .is_none_or(|a| a.iter().any(|v| v.as_str() == Some(framework)))
        })
    }

    /// `external-config`: a lint-config file or repository install that disagrees with what
    /// tangle runs for the tools it owns.
    fn owned_config(&self, ws: &Workspace<'_>) -> Result<Vec<Finding>> {
        Ok(sync::config_problems(ws.root(), &self.config, ws.files())?
            .into_iter()
            .map(|p| {
                let file = p.file.to_string_lossy().replace('\\', "/");
                let mut f = coverage_finding(&p.file, p.message);
                f.rule_id = CONFIG.id.to_string();
                f.fingerprint = fingerprint(CONFIG.id, &[file, p.key]);
                f
            })
            .collect())
    }

    /// Every file a catalog tool lints goes to an enabled tool; every manifest under a
    /// kustomization directory is one some kustomization names.
    fn coverage(&self, ws: &Workspace<'_>, k8s: Option<&kustomize::Rendered>) -> Vec<Finding> {
        let mut out = Vec::new();
        let mut uncovered = |rel: &Path, what: &str, enable: &str| {
            out.push(coverage_finding(
                rel,
                format!("{what} that no enabled tool lints: enable {enable}, or exempt it with a cited reason"),
            ));
        };
        for rel in ws.files() {
            let ext = rel.extension().and_then(|e| e.to_str());
            if ext == Some("tf") && !self.enabled("tflint") && !self.checkov_runs("terraform") {
                uncovered(rel, "a Terraform file", "[external.tflint]");
            } else if directives::is_dockerfile(rel) && !self.enabled("hadolint") && !self.checkov_runs("dockerfile") {
                uncovered(rel, "a Dockerfile", "[external.hadolint]");
            } else if outside::is_workflow(ws.root(), rel) && !self.enabled("actionlint") && !self.enabled("zizmor") {
                uncovered(
                    rel,
                    "a GitHub Actions file",
                    "[external.actionlint] and [external.zizmor]",
                );
            } else if matches!(ext, Some("sh" | "bash") | None)
                && !self.enabled("shellcheck")
                && outside::is_shell(ws.root(), rel)
            {
                uncovered(rel, "a shell script", "[external.shellcheck]");
            } else if kustomize::is_kustomization(rel) && self.kustomize.is_none() && !self.cited_off("kustomize") {
                uncovered(
                    rel,
                    "a kustomization",
                    "[external.kustomize] with kube-linter, kubeconform and checkov",
                );
            }
        }
        out.extend(self.source_coverage(ws));
        out.extend(self.missing.iter().map(|(tool, file)| missing_fact(tool, file)));
        if let Some(k8s) = k8s {
            let crds: Vec<&str> = k8s
                .options
                .crds
                .iter()
                .map(|d| d.trim_start_matches("./").trim_end_matches('/'))
                .collect();
            let under = &k8s.options.under;
            for rel in ws.files() {
                let yaml = matches!(rel.extension().and_then(|e| e.to_str()), Some("yaml" | "yml"));
                let in_scope = under.iter().any(|d| {
                    let d = d.trim_start_matches("./").trim_end_matches('/');
                    d.is_empty() || d == "." || rel.starts_with(d)
                });
                if !yaml || !in_scope || kustomize::is_kustomization(rel) || crds.iter().any(|c| rel.starts_with(c)) {
                    continue;
                }
                // Only manifests beside a kustomization: other YAML under `under` is not
                // claimed to be cluster input.
                let beside = rel.parent().is_some_and(|d| {
                    ["kustomization.yaml", "kustomization.yml", "Kustomization"]
                        .iter()
                        .any(|k| ws.root().join(d).join(k).is_file())
                });
                if beside && !k8s.referenced.contains(rel) {
                    out.push(coverage_finding(
                        rel,
                        "a manifest beside a kustomization that no kustomization names: it is in the repository but not the cluster".into(),
                    ));
                }
            }
        }
        out
    }

    /// A finding for each source file no tool of its language covers.
    fn source_coverage(&self, ws: &Workspace<'_>) -> Vec<Finding> {
        ws.files()
            .iter()
            .filter_map(|rel| {
                let (what, langs) = detect::language_tools(rel)?;
                if langs.iter().any(|t| self.covers(t, rel)) {
                    return None;
                }
                let sections: Vec<String> = langs.iter().map(|t| format!("[external.{t}]")).collect();
                Some(coverage_finding(
                    rel,
                    format!(
                        "{what} that no enabled tool lints: enable {} with a root above it, or exempt it with a cited reason",
                        sections.join(" or ")
                    ),
                ))
            })
            .collect()
    }

    /// Whether `tool` covers `rel`: it is enabled with a root above it, or a cited
    /// `enabled = false` switched it off (the citation is the recorded decision).
    fn covers(&self, tool: &str, rel: &Path) -> bool {
        self.cited_off(tool)
            || self.configured.iter().any(|(t, table)| {
                t.name == tool
                    && (t.scope)(table).is_ok_and(|dirs| {
                        dirs.iter().any(|d| {
                            let d = d.trim_start_matches("./").trim_end_matches('/');
                            d.is_empty() || d == "." || rel.starts_with(d)
                        })
                    })
            })
    }

    /// A `suppression-uncited` finding for each `enabled = false`, and for `only`, whose reason
    /// cites no record: the tool, or its every rule, still runs.
    fn uncited_switches(&self, ws: &Workspace<'_>) -> Vec<Finding> {
        let file = ws
            .project()
            .config_file()
            .map_or_else(|| "tangle.toml".into(), Path::to_path_buf);
        let text = std::fs::read_to_string(ws.root().join(&file)).unwrap_or_default();
        let off = self.disabled.iter().filter_map(|d| {
            let (tool, why) = (d.tool.as_str(), d.problem.as_ref()?);
            let message = format!("`enabled = false` for {tool} {why}: {tool} still runs");
            Some((tool, message, format!("config:external:{tool}")))
        });
        let only = self.uncited_only.iter().map(|why| {
            let message = format!("`only` for ruff {why}: ruff still runs every rule");
            ("ruff", message, "config:external:ruff:only".to_string())
        });
        off.chain(only)
            .map(|(tool, message, key)| {
                let line = text
                    .lines()
                    .position(|l| names_section(l, tool))
                    .and_then(|i| u32::try_from(i + 1).ok())
                    .unwrap_or(1);
                let site = Site {
                    file: file.clone(),
                    span: Span {
                        start_line: line,
                        start_column: 1,
                        end_line: line,
                        end_column: 1,
                    },
                };
                tangle_core::exempt::uncited(&site, message, &key)
            })
            .collect()
    }

    fn uncited_directives(&self, ws: &Workspace<'_>, oxlint: &HashSet<PathBuf>) -> Result<Vec<Finding>> {
        let records = ws.config().record_prefixes();
        let mut out = Vec::new();
        for (tool, table) in &self.tools {
            let dirs: Vec<PathBuf> = (tool.scope)(table)?
                .iter()
                .map(|d| PathBuf::from(d.trim_start_matches("./").trim_start_matches('.')))
                .collect();
            let covers = |rel: &PathBuf| {
                dirs.iter().any(|d| rel.starts_with(d)) || (tool.name == "oxlint" && oxlint.contains(rel))
            };
            let only = selection(tool, table);
            let found: Vec<Finding> = ws
                .files()
                .par_iter()
                .filter(|rel| tool.directives.reads(rel) && covers(rel))
                .flat_map_iter(|rel| {
                    let text = std::fs::read_to_string(ws.root().join(rel)).unwrap_or_default();
                    directives::uncited(
                        tool.name,
                        tool.directives,
                        rel,
                        &text,
                        ws.root(),
                        &records,
                        only.as_ref(),
                    )
                })
                .collect();
            out.extend(found);
        }
        Ok(out)
    }
}

/// Whether a line of `tangle.toml` opens or sets `[external.<tool>]`: its header (with a
/// sub-table or a trailing comment), a dotted `external.<tool>.enabled` key, or an inline
/// `<tool> = { … }` table.
fn names_section(line: &str, tool: &str) -> bool {
    let l: String = line
        .split('#')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let l = l.replace('"', "");
    l.starts_with(&format!("[external.{tool}]"))
        || l.starts_with(&format!("[external.{tool}."))
        || l.starts_with(&format!("external.{tool}."))
        || l.starts_with(&format!("{tool}={{"))
}

#[cfg(test)]
#[test]
fn a_switch_is_found_in_every_form_toml_takes() {
    for line in [
        "[external.clippy]",
        "[ external.clippy ] # off",
        "[external.clippy.rule-options]",
        "external.clippy.enabled = false",
        "clippy = { enabled = false }",
        "[\"external\".\"clippy\"]",
    ] {
        assert!(names_section(line, "clippy"), "{line}");
    }
    assert!(!names_section("[external.clippy-extra]", "clippy"));
    assert!(!names_section("# [external.clippy]", "clippy"));
}

fn coverage_finding(rel: &Path, message: String) -> Finding {
    let file = rel.to_string_lossy().replace('\\', "/");
    Finding {
        fingerprint: fingerprint(COVERAGE.id, &[file]),
        rule_id: COVERAGE.id.to_string(),
        severity: Severity::Error,
        message,
        location: Site {
            file: rel.to_path_buf(),
            span: Span {
                start_line: 1,
                start_column: 1,
                end_line: 1,
                end_column: 1,
            },
        },
        related: Vec::new(),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

/// The one finding that a tool has something to lint and needs a fact first. Keyed by the tool,
/// so it stays itself as files come and go.
fn missing_fact(tool: &str, file: &Path) -> Finding {
    let message = match tool {
        "kubeconform" => {
            "kubeconform can check this cluster against the Kubernetes schemas once tangle knows its version: set \
             [external.kubeconform] kubernetes-version"
        }
        _ => {
            "squawk can lint these migrations once tangle knows whether the migration runner wraps each file in a \
             transaction: set [external.squawk] assume-in-transaction (squawk reads Postgres only)"
        }
    };
    let mut f = coverage_finding(
        file,
        format!("{message}; or switch it off with `enabled = false` and a cited reason"),
    );
    f.fingerprint = fingerprint(COVERAGE.id, &[format!("needs a fact: {tool}")]);
    f
}

/// A detected kustomization that cannot be built.
fn build_finding(broken: &kustomize::Broken) -> Finding {
    let mut f = coverage_finding(
        &broken.kustomization,
        format!(
            "{:#}. The Kubernetes linters did not run: what is missing from the cluster would show up as findings about \
             the rest. Fix it, or leave it out with `[external.kustomize] under` or `exclude`, and they run again. \
             Exempting this finding, or switching kustomize off, each with a cited reason, leaves them off",
            broken.error
        ),
    );
    f.rule_id = BUILD.id.to_string();
    f.fingerprint = fingerprint(BUILD.id, &[broken.kustomization.to_string_lossy().replace('\\', "/")]);
    f
}

/// The one finding for everything a detected tool could not evaluate. Keyed by the tool alone:
/// batches and error texts change from run to run.
fn not_evaluated(tool: &str, file: &Path, failures: &[String]) -> Finding {
    let mut f = coverage_finding(
        file,
        format!(
            "{tool} could not evaluate all of its input: {}. Fix the file or `exclude` it, or switch {tool} off with \
             `enabled = false` and a cited reason",
            failures.join("; ")
        ),
    );
    f.rule_id = format!("{tool}/{NOT_EVALUATED}");
    f.fingerprint = fingerprint(&f.rule_id, &[]);
    f
}

/// ` (given a, b, c and 4 more)`: the workspace files among a job's arguments.
fn handed(args: &[String], files: &[PathBuf]) -> String {
    const SHOWN: usize = 3;
    let known: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let given: Vec<&str> = args
        .iter()
        .map(|a| a.strip_prefix("--lockfile=").unwrap_or(a))
        .filter(|a| known.contains(Path::new(a)))
        .collect();
    let shown = given.iter().take(SHOWN).copied().collect::<Vec<_>>().join(", ");
    match given.len() {
        0 => String::new(),
        n if n <= SHOWN => format!(" (given {shown})"),
        n => format!(" (given {shown} and {} more)", n - SHOWN),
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

/// What a job reported, each with the tool that reported it.
type Reported = Vec<(&'static str, Raw)>;

/// What each detected tool could not evaluate.
type Failures = BTreeMap<&'static str, Vec<String>>;

/// One finished job.
struct Done {
    tool: &'static str,
    args: Vec<String>,
    result: Result<Reported>,
}

/// Run every job, `width` at a time, and parse each as it finishes.
fn run_pool(jobs: Vec<Job>, root: &Path, width: usize) -> Vec<Done> {
    let queue = Mutex::new(jobs.into_iter().collect::<std::collections::VecDeque<_>>());
    let results: Mutex<Vec<Done>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..width {
            s.spawn(|| {
                loop {
                    let Some(job) = queue.lock().expect("queue").pop_front() else {
                        break;
                    };
                    let result = run_one(&job, root).with_context(|| job.label.clone());
                    results.lock().expect("results").push(Done {
                        tool: job.tool,
                        args: job.args,
                        result,
                    });
                }
            });
        }
    });
    results.into_inner().expect("results")
}

/// Variables outside tools read as configuration; a hermetic job runs without them.
const SCRUBBED_PREFIXES: [&str; 19] = [
    // clippy: CLIPPY_CONF_DIR, CLIPPY_ARGS (tangle sets the one it means), and the rustc flags a
    // variable could add, `--cap-lints` among them.
    "CLIPPY_",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
    "RUFF_",
    "TY_",
    "BIOME_",
    "OXLINT_",
    "OXC_",
    "TSGOLINT_",
    "SQUAWK_",
    "SHELLCHECK_",
    "HADOLINT_",
    "BC_",
    "CKV_",
    "CHECKOV_",
    "TFLINT_",
    "ACTIONLINT_",
    "ZIZMOR_",
];

/// Remove every variable an outside tool reads as configuration from `cmd`'s environment.
pub(crate) fn scrub(cmd: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key
            .to_str()
            .is_some_and(|k| SCRUBBED_PREFIXES.iter().any(|p| k.starts_with(p)))
        {
            cmd.env_remove(key);
        }
    }
}

/// A per-run directory for generated configs and rendered manifests, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Result<Self> {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("tangle-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_one(job: &Job, root: &Path) -> Result<Reported> {
    let started = std::time::Instant::now();
    let mut cmd = Command::new(&job.program);
    cmd.args(&job.args).current_dir(&job.cwd).stdin(Stdio::null());
    if job.hermetic {
        scrub(&mut cmd);
    }
    cmd.envs(job.env.iter().map(|(k, v)| (k, v)));
    let out = cmd
        .output()
        .map_err(|e| Unavailable(format!("cannot run {}: {e}", job.program.display())))?;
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
