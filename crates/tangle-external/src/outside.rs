//! The outside linters: fetched at tangle's pinned versions (see [`crate::catalog`]), run at
//! their strictest, and fed the files git sees.
//!
//! Strictness is tangle's, not the repository's: every check is on at the lowest severity, and
//! no tool reads a config file of the repository's (tangle writes its own and passes it
//! explicitly, which also stops a developer's `~/.shellcheckrc` or `~/.checkov.yaml` from
//! counting). A check a repository turns off is an `[[exemptions]]` entry with a cited reason.
//! The only `[external.<tool>]` options are facts about the repository: actionlint's runner
//! labels, kubeconform's Kubernetes version.
//!
//! Each tool is held to the trust checks: one that evaluated nothing it should have, one that
//! left out an input and one that exits outside its documented codes never pass. For a tool with
//! an `[external.<tool>]` section, each is a run error, and so is having nothing to lint. For one
//! tangle detected ([`crate::detect`]) each is a `<tool>/not-evaluated` finding, and the other
//! linters still run.

use crate::catalog::{self, Unavailable};
use crate::directives::{self, is_dockerfile};
use crate::paths::{project_path, slash};
use crate::tools::{
    Ctx, Job, Output, Raw, Tool, accept, here, json, nothing_to_lint, options, outside_job, raw, routed, tail, write,
};
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const OUTSIDE: &[Tool] = &[
    Tool {
        name: "actionlint",
        family: "actionlint/",
        summary: "actionlint on workflows and action metadata, with the pinned shellcheck on every `run:`",
        plan: actionlint,
        scope: everywhere,
        directives: &directives::NO_DIRECTIVES,
    },
    Tool {
        name: "zizmor",
        family: "zizmor/",
        summary: "zizmor's audits of GitHub Actions, pedantic persona, every severity, offline",
        plan: zizmor,
        scope: everywhere,
        directives: &directives::ZIZMOR,
    },
    Tool {
        name: "shellcheck",
        family: "shellcheck/",
        summary: "shellcheck with every optional check, on scripts and composite actions' `run:` steps",
        plan: shellcheck,
        scope: everywhere,
        directives: &directives::SHELLCHECK,
    },
    Tool {
        name: "hadolint",
        family: "hadolint/",
        summary: "hadolint on every Dockerfile, failing at style",
        plan: hadolint,
        scope: everywhere,
        directives: &directives::HADOLINT,
    },
    Tool {
        name: "tflint",
        family: "tflint/",
        summary: "tflint's whole terraform ruleset on every Terraform root, failing at notice",
        plan: tflint,
        scope: everywhere,
        directives: &directives::TFLINT,
    },
    Tool {
        name: "checkov",
        family: "checkov/",
        summary: "every checkov check on Terraform, Dockerfiles, GitHub Actions and the rendered cluster",
        plan: checkov,
        scope: everywhere,
        directives: &directives::CHECKOV,
    },
    Tool {
        name: "kube-linter",
        family: "kube-linter/",
        summary: "every kube-linter built-in check on the rendered cluster",
        plan: kube_linter,
        scope: everywhere,
        directives: &directives::KUBE_LINTER,
    },
    Tool {
        name: "kubeconform",
        family: "kubeconform/",
        summary: "the rendered cluster against strict core and CRD schemas",
        plan: kubeconform,
        scope: everywhere,
        directives: &directives::NO_DIRECTIVES,
    },
    Tool {
        name: "osv-scanner",
        family: "osv-scanner/",
        summary: "known vulnerabilities in every lockfile's dependencies (queries osv.dev)",
        plan: osv_scanner,
        scope: everywhere,
        directives: &directives::NO_DIRECTIVES,
    },
    Tool {
        name: "squawk",
        family: "squawk/",
        summary: "squawk on Postgres migrations, every rule including the opt-in ones",
        plan: crate::squawk::plan,
        scope: crate::squawk::scope,
        directives: &directives::SQUAWK,
    },
    Tool {
        name: "trufflehog",
        family: "trufflehog/",
        summary: "secrets in tracked files, every detector, unverified matches included",
        plan: trufflehog,
        scope: everywhere,
        directives: &directives::TRUFFLEHOG,
    },
];

fn everywhere(_: &toml::Table) -> Result<Vec<String>> {
    Ok(here())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoOptions {}

fn no_options(tool: &str, table: &toml::Table) -> Result<()> {
    options::<NoOptions>(tool, table).map(|_| ())
}

/// A workflow (`.github/workflows/*.yml`) or an action's metadata (`action.yml`).
pub fn is_workflow(root: &Path, rel: &Path) -> bool {
    is_workflow_file(rel) || is_action(root, rel)
}

/// A workflow: `.github/workflows/*.yml`. actionlint lints these, and reads the local actions
/// they use; handed an `action.yml` itself, it would parse it as a workflow.
pub fn is_workflow_file(rel: &Path) -> bool {
    let s = slash(rel);
    let yaml = s.ends_with(".yml") || s.ends_with(".yaml");
    yaml && s.starts_with(".github/workflows/") && !s[".github/workflows/".len()..].contains('/')
}

/// An action's metadata file: an `action.yml` with a top-level `runs:`. Another file of that
/// name is some other tool's.
pub fn is_action(root: &Path, rel: &Path) -> bool {
    matches!(
        rel.file_name().and_then(|n| n.to_str()),
        Some("action.yml" | "action.yaml")
    ) && yaml_text(root, rel).is_ok_and(|t| has_runs(&t))
}

/// A YAML file's text as its readers take it: without a byte-order mark, and with a byte that is
/// not UTF-8 replaced, so that one in a comment hides nothing.
fn yaml_text(root: &Path, rel: &Path) -> Result<String> {
    let bytes = std::fs::read(root.join(rel)).with_context(|| format!("reading {}", rel.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// Whether a YAML text has a top-level `runs` key. One that does not parse is read by line, so
/// that it still counts.
fn has_runs(text: &str) -> bool {
    if let Ok(docs) = tangle_select::doc::parse(text, tangle_select::doc::Format::Yaml)
        && docs.first().is_some_and(|d| d.get("runs").is_some())
    {
        return true;
    }
    text.lines().any(|l| {
        ["runs", "\"runs\"", "'runs'"]
            .iter()
            .any(|k| l.strip_prefix(k).is_some_and(|r| r.trim_start().starts_with(':')))
    })
}

/// A shell script: `.sh`/`.bash`, or no extension and a `sh`/`bash` shebang.
pub fn is_shell(root: &Path, rel: &Path) -> bool {
    match rel.extension().and_then(|e| e.to_str()) {
        Some("sh" | "bash") => true,
        Some(_) => false,
        None => {
            let mut head = [0u8; 64];
            let n = std::fs::File::open(root.join(rel))
                .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
                .unwrap_or(0);
            let head = String::from_utf8_lossy(&head[..n]);
            let Some(rest) = head.lines().next().and_then(|l| l.strip_prefix("#!")) else {
                return false;
            };
            let mut words = rest.split_whitespace();
            let mut program = words.next().unwrap_or("");
            if program.ends_with("/env") {
                program = words.find(|w| !w.starts_with('-')).unwrap_or("");
            }
            matches!(program.rsplit('/').next(), Some("sh" | "bash" | "dash" | "ksh"))
        }
    }
}

// ---- actionlint ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ActionlintOptions {
    /// Custom runner labels the repository's workflows use (a larger runner's name).
    #[serde(default)]
    runner_labels: Vec<String>,
}

fn actionlint(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o: ActionlintOptions = options("actionlint", table)?;
    let files = routed(ctx, is_workflow_file);
    if files.is_empty() {
        return ctx.nothing("actionlint", "workflow");
    }
    let program = catalog::ready("actionlint")?.program;
    let shellcheck = catalog::ready("shellcheck")?.program;
    let mut config = String::from("self-hosted-runner:\n  labels:");
    if o.runner_labels.is_empty() {
        config.push_str(" []\n");
    } else {
        config.push('\n');
        for l in &o.runner_labels {
            config.push_str(&format!("    - {}\n", serde_json::to_string(l)?));
        }
    }
    let config = write(&ctx.scratch.join("actionlint.yaml"), &config)?;
    let mut args = vec![
        format!("-config-file={config}"),
        "-format={{json .}}".into(),
        format!("-shellcheck={}", shellcheck.display()),
        // pyflakes is not pinned, so it is off: a result must not depend on the machine.
        "-pyflakes=".into(),
    ];
    args.extend(files);
    let mut job = outside_job(
        "actionlint",
        "actionlint".into(),
        ctx,
        program,
        args,
        20,
        Arc::new(parse_actionlint),
    );
    job.env
        .push(("SHELLCHECK_OPTS".into(), "--enable=all --severity=style".into()));
    Ok(vec![job])
}

fn parse_actionlint(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "actionlint")?;
    let json = json(out, "actionlint")?;
    let sc = regex::Regex::new(r"\b(SC\d{4})\b").expect("regex");
    Ok(json
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let kind = e["kind"].as_str().unwrap_or("unknown");
            let message = e["message"].as_str().unwrap_or_default();
            let code = match (kind, sc.captures(message)) {
                ("shellcheck", Some(c)) => c[1].to_string(),
                _ => kind.to_string(),
            };
            raw(
                code,
                message,
                project_path(e["filepath"].as_str().unwrap_or_default(), out.cwd, out.root),
                e["line"].as_u64().unwrap_or(1),
                e["column"].as_u64().unwrap_or(1),
            )
        })
        .collect())
}

// ---- zizmor ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ZizmorOptions {
    /// Run the online audits too (needs `GH_TOKEN`); a required check should not.
    #[serde(default)]
    online: bool,
}

fn zizmor(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o: ZizmorOptions = options("zizmor", table)?;
    let files = routed(ctx, |f| is_workflow(ctx.root, f));
    if files.is_empty() {
        return ctx.nothing("zizmor", "workflow or action.yml");
    }
    let program = catalog::ready("zizmor")?.program;
    let mut args: Vec<String> = [
        "--persona=pedantic",
        "--min-severity=informational",
        "--min-confidence=low",
        "--format=json",
        // The repository's zizmor.yml would turn audits off; that is an exemption's job.
        "--no-config",
        "--no-progress",
        "--color=never",
    ]
    .map(String::from)
    .to_vec();
    if !o.online {
        args.push("--offline".into());
    }
    args.extend(files);
    Ok(vec![outside_job(
        "zizmor",
        "zizmor".into(),
        ctx,
        program,
        args,
        10,
        Arc::new(parse_zizmor),
    )])
}

fn parse_zizmor(out: &Output<'_>) -> Result<Vec<Raw>> {
    // 0 clean, 10-14 by the highest severity found; 1 and 2 are zizmor's own errors.
    accept(out, &[0, 10, 11, 12, 13, 14], "zizmor")?;
    let json = json(out, "zizmor")?;
    let mut raws = Vec::new();
    for f in json.as_array().into_iter().flatten() {
        let locations = f["locations"].as_array().cloned().unwrap_or_default();
        let primary = locations
            .iter()
            .find(|l| l["symbolic"]["kind"].as_str() == Some("Primary"))
            .or(locations.first())
            .ok_or_else(|| anyhow!("a zizmor finding has no location"))?;
        let path = primary["symbolic"]["key"]["Local"]["given_path"]
            .as_str()
            .or(primary["symbolic"]["key"]["Local"]["verbatim_path"].as_str())
            .unwrap_or_default();
        let point = &primary["concrete"]["location"]["start_point"];
        raws.push(raw(
            f["ident"].as_str().unwrap_or("unknown"),
            f["desc"].as_str().unwrap_or_default(),
            project_path(path, out.cwd, out.root),
            point["row"].as_u64().unwrap_or(0) + 1,
            point["column"].as_u64().unwrap_or(0) + 1,
        ));
    }
    Ok(raws)
}

// ---- shellcheck ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ShellcheckOptions {
    /// Also check composite actions' bash `run:` steps, which actionlint never looks inside.
    #[serde(default = "yes")]
    composite_actions: bool,
}

fn yes() -> bool {
    true
}

const SHELLCHECK_FLAGS: [&str; 6] = [
    "--norc",
    "--enable=all",
    "--severity=style",
    "--external-sources",
    // A sourced path resolves from the script's own directory, as it does when the script runs.
    "--source-path=SCRIPTDIR",
    "--format=json1",
];

fn shellcheck(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o: ShellcheckOptions = options("shellcheck", table)?;
    let scripts = routed(ctx, |f| is_shell(ctx.root, f));
    let composite = if o.composite_actions {
        composite_scripts(ctx)?
    } else {
        Vec::new()
    };
    if scripts.is_empty() && composite.is_empty() {
        return ctx.nothing("shellcheck", "shell script");
    }
    let program = catalog::ready("shellcheck")?.program;
    let mut jobs = Vec::new();
    for (i, batch) in scripts.chunks(64).enumerate() {
        let mut args: Vec<String> = SHELLCHECK_FLAGS.map(String::from).to_vec();
        args.extend(batch.iter().cloned());
        jobs.push(outside_job(
            "shellcheck",
            format!("shellcheck batch {}", i + 1),
            ctx,
            program.clone(),
            args,
            3,
            Arc::new(|out: &Output<'_>| parse_shellcheck(out, &HashMap::new())),
        ));
    }
    if !composite.is_empty() {
        let mut origin = HashMap::new();
        let mut args: Vec<String> = SHELLCHECK_FLAGS.map(String::from).to_vec();
        for (n, step) in composite.into_iter().enumerate() {
            let path = ctx.scratch.join(format!("composite-step-{n}.sh"));
            write(&path, &step.script)?;
            args.push(path.to_string_lossy().into_owned());
            origin.insert(path, (step.action, step.offset));
        }
        let origin = Arc::new(origin);
        jobs.push(outside_job(
            "shellcheck",
            "shellcheck on composite actions".into(),
            ctx,
            program,
            args,
            3,
            Arc::new(move |out: &Output<'_>| parse_shellcheck(out, &origin)),
        ));
    }
    Ok(jobs)
}

/// One composite action's bash step, written out as a script.
struct Step {
    action: PathBuf,
    /// Script line `n` is action line `n + offset`.
    offset: i64,
    script: String,
}

/// Variables the Actions runner sets for every step.
const RUNNER_ENV: [&str; 11] = [
    "GITHUB_ACTION_PATH",
    "GITHUB_ENV",
    "GITHUB_OUTPUT",
    "GITHUB_PATH",
    "GITHUB_REF",
    "GITHUB_REPOSITORY",
    "GITHUB_RUN_ID",
    "GITHUB_SHA",
    "GITHUB_STEP_SUMMARY",
    "GITHUB_WORKSPACE",
    "RUNNER_TEMP",
];

/// Every bash `run:` step of every composite action. `${{ … }}` expressions become same-length
/// placeholders, as actionlint does for workflows, and the step's `env:` names are declared so
/// shellcheck does not report them as never assigned.
fn composite_scripts(ctx: &Ctx<'_>) -> Result<Vec<Step>> {
    let mut steps = Vec::new();
    for rel in ctx.files.iter().filter(|f| is_action(ctx.root, f)) {
        match action_scripts(ctx.root, rel) {
            Ok(found) => steps.extend(found),
            Err(e) => ctx.unreadable(e)?,
        }
    }
    Ok(steps)
}

/// Whether shellcheck has something to read in this file: a script, or a composite action with a
/// shell step. An action that does not parse counts, so that shellcheck says so.
#[must_use]
pub fn has_shell(root: &Path, rel: &Path) -> bool {
    is_shell(root, rel) || (is_action(root, rel) && action_scripts(root, rel).map_or(true, |s| !s.is_empty()))
}

fn action_scripts(root: &Path, rel: &Path) -> Result<Vec<Step>> {
    static EXPR: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)\$\{\{.*?\}\}").expect("regex"));
    let mut steps = Vec::new();
    {
        let text = yaml_text(root, rel)?;
        let docs = tangle_select::doc::parse(&text, tangle_select::doc::Format::Yaml)
            .with_context(|| format!("cannot parse {}", rel.display()))?;
        let Some(runs) = docs.first().and_then(|d| d.get("runs")) else {
            return Ok(steps);
        };
        if runs.get("using").and_then(|u| u.text()) != Some("composite") {
            return Ok(steps);
        }
        for step in runs.get("steps").map(|s| s.children()).unwrap_or_default() {
            let Some(run) = step.get("run") else { continue };
            let shell = step.get("shell").and_then(|s| s.text()).unwrap_or("bash");
            if !(shell.starts_with("bash") || shell.starts_with("sh")) {
                continue;
            }
            let body = run.text().unwrap_or_default();
            let mut names: Vec<String> = RUNNER_ENV.map(String::from).to_vec();
            if let Some(env) = step.get("env")
                && let tangle_select::doc::Value::Map(entries) = &env.value
            {
                names.extend(entries.iter().filter_map(|(k, _)| k.text().map(str::to_string)));
            }
            let mut script = String::from("#!/usr/bin/env bash\n");
            for n in &names {
                script.push_str(&format!("export {n}=\"${{{n}:-}}\"\n"));
            }
            let header = 1 + names.len() as i64;
            script.push_str(&EXPR.replace_all(body, |c: &regex::Captures| "_".repeat(c[0].len())));
            steps.push(Step {
                action: rel.to_path_buf(),
                offset: i64::from(run.line) - 1 - header,
                script,
            });
        }
    }
    Ok(steps)
}

fn parse_shellcheck(out: &Output<'_>, origin: &HashMap<PathBuf, (PathBuf, i64)>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "shellcheck")?;
    let json = json(out, "shellcheck")?;
    let mut raws = Vec::new();
    for c in json["comments"].as_array().into_iter().flatten() {
        let file = c["file"].as_str().unwrap_or_default();
        let line = c["line"].as_i64().unwrap_or(1);
        let (path, line) = match origin.get(Path::new(file)) {
            Some((action, offset)) => (action.clone(), (line + offset).max(1)),
            None => (project_path(file, out.cwd, out.root), line),
        };
        raws.push(raw(
            format!("SC{}", c["code"].as_u64().unwrap_or(0)),
            c["message"].as_str().unwrap_or_default(),
            path,
            line as u64,
            c["column"].as_u64().unwrap_or(1),
        ));
    }
    Ok(raws)
}

// ---- hadolint ----

fn hadolint(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    no_options("hadolint", table)?;
    let files = routed(ctx, is_dockerfile);
    if files.is_empty() {
        return ctx.nothing("hadolint", "Dockerfile");
    }
    let program = catalog::ready("hadolint")?.program;
    // Every level hadolint emits fails, down to style; no label schema is invented.
    let config = write(&ctx.scratch.join("hadolint.yaml"), "failure-threshold: style\n")?;
    Ok(files
        .chunks(32)
        .enumerate()
        .map(|(i, batch)| {
            let mut args = vec![
                "--config".into(),
                config.clone(),
                "--format".into(),
                "json".into(),
                "--no-color".into(),
            ];
            args.extend(batch.iter().cloned());
            outside_job(
                "hadolint",
                format!("hadolint batch {}", i + 1),
                ctx,
                program.clone(),
                args,
                3,
                Arc::new(parse_hadolint),
            )
        })
        .collect())
}

fn parse_hadolint(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "hadolint")?;
    // An unreadable input aborts hadolint with exit 1 and no JSON, which would read as clean.
    if out.stdout.trim().is_empty() && out.code != Some(0) {
        bail!("hadolint aborted: {}", tail(out.stderr, out.stdout));
    }
    if out.stdout.trim().is_empty() {
        return Ok(Vec::new());
    }
    let json = json(out, "hadolint")?;
    Ok(json
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            raw(
                f["code"].as_str().unwrap_or("unknown"),
                f["message"].as_str().unwrap_or_default(),
                project_path(f["file"].as_str().unwrap_or_default(), out.cwd, out.root),
                f["line"].as_u64().unwrap_or(1),
                f["column"].as_u64().unwrap_or(1),
            )
        })
        .collect())
}

// ---- tflint ----

#[must_use]
pub fn is_terraform(rel: &Path) -> bool {
    rel.extension().and_then(|e| e.to_str()) == Some("tf")
}

/// Every directory holding a `.tf` file.
fn terraform_roots(ctx: &Ctx<'_>) -> Vec<String> {
    let mut roots: Vec<String> = ctx
        .files
        .iter()
        .filter(|f| is_terraform(f))
        .map(|f| slash(f.parent().unwrap_or(Path::new(""))))
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

fn tflint(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    no_options("tflint", table)?;
    let roots = terraform_roots(ctx);
    if roots.is_empty() {
        return ctx.nothing("tflint", "Terraform (.tf) file");
    }
    let program = catalog::ready("tflint")?.program;
    // The bundled terraform ruleset, every rule; an empty plugin dir, so a developer's
    // ~/.tflint.d cannot replace it.
    let config = write(
        &ctx.scratch.join("tflint.hcl"),
        "config {\n  format = \"json\"\n}\n\nplugin \"terraform\" {\n  enabled = true\n  preset  = \"all\"\n}\n",
    )?;
    let plugins = ctx.scratch.join("tflint-plugins");
    std::fs::create_dir_all(&plugins)?;
    Ok(roots
        .iter()
        .map(|r| {
            let dir = if r.is_empty() { ".".to_string() } else { r.clone() };
            let args = vec![
                format!("--chdir={dir}"),
                format!("--config={config}"),
                "--format=json".into(),
                "--minimum-failure-severity=notice".into(),
            ];
            let mut job = outside_job(
                "tflint",
                format!("tflint in {dir}"),
                ctx,
                program.clone(),
                args,
                5,
                Arc::new(parse_tflint),
            );
            job.env
                .push(("TFLINT_PLUGIN_DIR".into(), plugins.to_string_lossy().into_owned()));
            job
        })
        .collect())
}

fn parse_tflint(out: &Output<'_>) -> Result<Vec<Raw>> {
    // 0 clean, 2 issues found; anything else is tflint failing.
    accept(out, &[0, 2], "tflint")?;
    let json = json(out, "tflint")?;
    if let Some(errors) = json["errors"].as_array().filter(|e| !e.is_empty()) {
        bail!("tflint could not evaluate: {}", serde_json::to_string(errors)?);
    }
    Ok(json["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let range = &i["range"];
            raw(
                i["rule"]["name"].as_str().unwrap_or("unknown"),
                i["message"].as_str().unwrap_or_default(),
                project_path(range["filename"].as_str().unwrap_or_default(), out.cwd, out.root),
                range["start"]["line"].as_u64().unwrap_or(1),
                range["start"]["column"].as_u64().unwrap_or(1),
            )
        })
        .collect())
}

// ---- checkov ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct CheckovOptions {
    /// Frameworks to run; default: each one the repository has input for.
    #[serde(default)]
    frameworks: Option<Vec<String>>,
    /// Frameworks allowed to evaluate nothing: checkov has no rule for any resource type the
    /// repository uses there, yet still runs so a covered type is checked the day it appears.
    #[serde(default)]
    may_evaluate_nothing: Vec<String>,
}

const FRAMEWORKS: [&str; 4] = ["terraform", "dockerfile", "github_actions", "kubernetes"];

/// Where a checkov finding's file is, and which inputs must each show up in its report.
///
/// checkov drops an input it cannot read without counting a parsing error: 3.3.29 skips a
/// whole workflow whose `cancel-in-progress` is an expression (seekless's `ci.yml` and
/// `infra.yml` were never checked by infra_lint for this reason). So each workflow, Dockerfile
/// and rendered root handed to checkov must have at least one check result, or the run fails.
enum CheckovInputs {
    /// Terraform directories: a file with no resource (`variables.tf`) legitimately has none.
    Terraform,
    /// Dockerfiles, by project path.
    Dockerfiles(Vec<PathBuf>),
    /// Workflows copied to `scratch/.github/workflows/`: report path (`/workflows/x.yml`) to
    /// project path.
    Workflows(HashMap<String, PathBuf>),
    /// Rendered roots: rendered file to (kustomization, root dir), and the rendered files that
    /// hold a kind checkov has checks for (it has none for a Namespace, a CRD or a custom
    /// resource, so a root of only those is legitimately unread).
    Rendered(HashMap<String, (PathBuf, String)>, std::collections::HashSet<String>),
}

/// The kinds checkov 3.3.29's kubernetes checks read, from running it on one object of each
/// built-in kind. A kind missing here only loosens the check that every root was read.
const CHECKOV_KINDS: [&str; 18] = [
    "ClusterRole",
    "ClusterRoleBinding",
    "ConfigMap",
    "CronJob",
    "DaemonSet",
    "Deployment",
    "Ingress",
    "Job",
    "Pod",
    "PodSecurityPolicy",
    "ReplicaSet",
    "ReplicationController",
    "Role",
    "RoleBinding",
    "Secret",
    "Service",
    "ServiceAccount",
    "StatefulSet",
];

/// Whether rendered YAML holds an object checkov has a check for. A custom resource may share a
/// kind's name (Knative's `Service`), so the API group must be a built-in one.
fn checkov_reads(rendered: &str) -> bool {
    let value = |l: &str, key: &str| {
        l.strip_prefix(key)
            .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
    };
    rendered.split("\n---").any(|doc| {
        let builtin = doc
            .lines()
            .find_map(|l| value(l, "apiVersion:"))
            .is_some_and(|v| match v.split_once('/') {
                None => true,
                Some((group, _)) => !group.contains('.') || group.ends_with(".k8s.io"),
            });
        builtin
            && doc
                .lines()
                .find_map(|l| value(l, "kind:"))
                .is_some_and(|k| CHECKOV_KINDS.contains(&k.as_str()))
    })
}

/// A workflow as checkov can read it: an expression-valued `cancel-in-progress`, which no
/// checkov check reads, becomes `true` on the same line, so line numbers still hold.
pub(crate) fn checkov_workflow(text: &str) -> String {
    static CANCEL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^(\s*cancel-in-progress:\s*)\$\{\{.*\}\}[ \t]*$").expect("regex")
    });
    CANCEL.replace_all(text, "${1}true").into_owned()
}

/// Whether checkov runs a framework: the ones named, else each with something to read.
fn wants(ctx: &Ctx<'_>, named: Option<&[String]>, framework: &str) -> bool {
    match named {
        // Nothing is rendered when a kustomization does not build, and a finding says so.
        Some(list) => list.iter().any(|x| x == framework) && !(framework == "kubernetes" && ctx.k8s_broken),
        None => has_input(ctx, framework),
    }
}

/// Whether the repository has something for a checkov framework to read.
fn has_input(ctx: &Ctx<'_>, framework: &str) -> bool {
    let any = |pred: fn(&Path) -> bool| ctx.files.iter().any(|f| pred(f));
    match framework {
        "terraform" => any(is_terraform),
        "dockerfile" => any(is_dockerfile),
        "github_actions" => any(is_workflow_file),
        "kubernetes" => ctx.k8s.is_some_and(|k| k.roots.iter().any(|r| !r.vendored)),
        _ => false,
    }
}

/// checkov reads a workflow only under a `.github/workflows/` directory, so it reads copies in the
/// run's scratch directory: that directory, and the workflow each copy stands for.
fn checkov_workflows(ctx: &Ctx<'_>) -> Result<(String, HashMap<String, PathBuf>)> {
    let dir = ctx.scratch.join("checkov-workflows/.github");
    std::fs::create_dir_all(dir.join("workflows")).with_context(|| format!("creating {}", dir.display()))?;
    let mut copies = HashMap::new();
    for f in ctx.files.iter().filter(|f| is_workflow_file(f)) {
        let name = f.file_name().expect("a workflow file has a name").to_string_lossy();
        let text = match yaml_text(ctx.root, f) {
            Ok(text) => text,
            Err(e) => {
                ctx.unreadable(e)?;
                continue;
            }
        };
        write(&dir.join("workflows").join(&*name), &checkov_workflow(&text))?;
        copies.insert(format!("/workflows/{name}"), f.clone());
    }
    Ok((dir.to_string_lossy().into_owned(), copies))
}

/// checkov's arguments for the renders it lints, and what it is expected to read in them.
fn checkov_renders(k8s: &crate::kustomize::Rendered) -> Result<(Vec<String>, CheckovInputs)> {
    let mut origin = HashMap::new();
    let mut builtin = std::collections::HashSet::new();
    let mut targets = Vec::new();
    for r in k8s.roots.iter().filter(|r| !r.vendored) {
        let abs = r.file.to_string_lossy().into_owned();
        targets.extend(["-f".to_string(), abs.clone()]);
        let text = std::fs::read_to_string(&r.file).with_context(|| format!("reading {abs}"))?;
        if checkov_reads(&text) {
            builtin.insert(abs.clone());
        }
        origin.insert(abs, (r.kustomization.clone(), r.dir.clone()));
    }
    Ok((targets, CheckovInputs::Rendered(origin, builtin)))
}

fn known_frameworks(o: &CheckovOptions) -> Result<()> {
    for f in o.frameworks.iter().flatten().chain(&o.may_evaluate_nothing) {
        if !FRAMEWORKS.contains(&f.as_str()) {
            bail!(
                "[external.checkov] unknown framework {f:?} (known: {})",
                FRAMEWORKS.join(", ")
            );
        }
    }
    Ok(())
}

fn checkov(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o: CheckovOptions = options("checkov", table)?;
    known_frameworks(&o)?;
    let tf_roots = terraform_roots(ctx);
    let dockerfiles = routed(ctx, is_dockerfile);
    let has_workflows = ctx.files.iter().any(|f| is_workflow_file(f));
    let wanted = |f: &str| wants(ctx, o.frameworks.as_deref(), f);
    let program = catalog::ready("checkov")?.program;
    // An explicit config stops checkov reading ~/.checkov.yaml or a .checkov.yaml in the cwd.
    // Not `quiet`: passed checks are how each input is shown to have been read.
    let config = write(&ctx.scratch.join("checkov.yaml"), "compact: true\n")?;
    let base = |framework: &str| -> Vec<String> {
        vec![
            "--framework".into(),
            framework.into(),
            "--config-file".into(),
            config.clone(),
            "--skip-download".into(),
            "--download-external-modules".into(),
            "false".into(),
            "--output".into(),
            "json".into(),
        ]
    };
    let mut jobs = Vec::new();
    let mut push = |framework: &'static str, label: String, targets: Vec<String>, inputs: Arc<CheckovInputs>| {
        let lenient = o.may_evaluate_nothing.iter().any(|f| f == framework);
        let mut args = base(framework);
        args.extend(targets);
        let mut job = outside_job(
            "checkov",
            label,
            ctx,
            program.clone(),
            args,
            60,
            Arc::new(move |out: &Output<'_>| parse_checkov(out, framework, lenient, &inputs)),
        );
        // One worker inside tangle's pool: checkov's own runner otherwise starts one per core in
        // every job (.minerva/knowledge/2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool.md).
        job.env = vec![
            ("CHECKOV_PARALLELIZATION_TYPE".into(), "none".into()),
            ("CHECKOV_WORKERS_NUMBER".into(), "1".into()),
        ];
        jobs.push(job);
    };
    let terraform = Arc::new(CheckovInputs::Terraform);
    if wanted("terraform") {
        if tf_roots.is_empty() {
            return Err(nothing_to_lint("checkov", "Terraform (.tf) file"));
        }
        for r in &tf_roots {
            let dir = if r.is_empty() { ".".into() } else { r.clone() };
            push(
                "terraform",
                format!("checkov terraform in {dir}"),
                vec!["-d".into(), dir],
                terraform.clone(),
            );
        }
    }
    if wanted("dockerfile") {
        if dockerfiles.is_empty() {
            return Err(nothing_to_lint("checkov", "Dockerfile"));
        }
        let targets = dockerfiles.iter().flat_map(|f| ["-f".to_string(), f.clone()]).collect();
        let inputs = CheckovInputs::Dockerfiles(dockerfiles.iter().map(PathBuf::from).collect());
        push("dockerfile", "checkov dockerfile".into(), targets, Arc::new(inputs));
    }
    if wanted("github_actions") {
        if !has_workflows {
            return Err(nothing_to_lint("checkov", "workflow"));
        }
        let (dir, copies) = checkov_workflows(ctx)?;
        if !copies.is_empty() {
            push(
                "github_actions",
                "checkov github_actions".into(),
                vec!["-d".into(), dir],
                Arc::new(CheckovInputs::Workflows(copies)),
            );
        }
    }
    if wanted("kubernetes") {
        let k8s = ctx
            .k8s
            .ok_or_else(|| anyhow!("[external.checkov] kubernetes needs [external.kustomize] to render the cluster"))?;
        let (targets, inputs) = checkov_renders(k8s)?;
        push("kubernetes", "checkov kubernetes".into(), targets, Arc::new(inputs));
    }
    if jobs.is_empty() && !ctx.k8s_broken {
        return ctx.nothing("checkov", "Terraform, Dockerfile, workflow or kustomize root");
    }
    Ok(jobs)
}

fn parse_checkov(out: &Output<'_>, framework: &str, lenient: bool, inputs: &CheckovInputs) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], &format!("checkov {framework}"))?;
    let stdout = out.stdout.trim();
    let parsed: serde_json::Value = if stdout.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(stdout)
            .with_context(|| format!("checkov printed no JSON report: {}", tail(out.stderr, out.stdout)))?
    };
    let reports: Vec<serde_json::Value> = match parsed {
        serde_json::Value::Array(a) => a,
        other => vec![other],
    };
    let evaluated: u64 = reports
        .iter()
        .map(|r| {
            let s = r.get("summary").unwrap_or(r);
            ["passed", "failed", "skipped"]
                .iter()
                .map(|k| s[*k].as_u64().unwrap_or(0))
                .sum::<u64>()
        })
        .sum();
    // "No runners" (a framework/file mismatch) exits 0 with an empty summary.
    let nothing_expected = matches!(inputs, CheckovInputs::Rendered(_, read) if read.is_empty());
    if evaluated == 0 && !lenient && !nothing_expected {
        bail!("checkov {framework} evaluated nothing");
    }
    // Each check result's file, as the project path (or rendered file) it stands for.
    let file_of = |c: &serde_json::Value| -> String {
        match inputs {
            CheckovInputs::Workflows(copies) => {
                let rel = c["file_path"].as_str().unwrap_or_default();
                copies
                    .get(rel)
                    .map_or_else(|| rel.to_string(), |p| p.to_string_lossy().into_owned())
            }
            CheckovInputs::Rendered(..) => c["file_abs_path"].as_str().unwrap_or_default().to_string(),
            _ => project_path(c["file_abs_path"].as_str().unwrap_or_default(), out.cwd, out.root)
                .to_string_lossy()
                .into_owned(),
        }
    };
    let mut raws = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for r in &reports {
        let Some(results) = r.get("results") else { continue };
        if let Some(errors) = results["parsing_errors"].as_array().filter(|e| !e.is_empty()) {
            bail!("checkov {framework} could not parse {}", serde_json::to_string(errors)?);
        }
        for kind in ["passed_checks", "skipped_checks"] {
            for c in results[kind].as_array().into_iter().flatten() {
                seen.insert(file_of(c));
            }
        }
        for c in results["failed_checks"].as_array().into_iter().flatten() {
            let file = file_of(c);
            seen.insert(file.clone());
            let id = c["check_id"].as_str().unwrap_or("unknown");
            let name = c["check_name"].as_str().unwrap_or_default();
            if let CheckovInputs::Rendered(origin, _) = inputs
                && let Some((kustomization, _root)) = origin.get(&file)
            {
                let resource = c["resource"].as_str().unwrap_or_default();
                let object = resource.replacen('.', "/", 2);
                raws.push(raw(id, format!("{object}: {name}"), kustomization.clone(), 1, 1));
            } else {
                let line = c["file_line_range"][0].as_u64().unwrap_or(1);
                raws.push(raw(id, name, PathBuf::from(file), line, 1));
            }
        }
    }
    let expected: Vec<(String, String)> = match inputs {
        CheckovInputs::Terraform => Vec::new(),
        CheckovInputs::Dockerfiles(files) => files
            .iter()
            .map(|f| (f.to_string_lossy().into_owned(), f.display().to_string()))
            .collect(),
        CheckovInputs::Workflows(copies) => copies
            .values()
            .map(|f| (f.to_string_lossy().into_owned(), f.display().to_string()))
            .collect(),
        CheckovInputs::Rendered(origin, builtin) => origin
            .iter()
            .filter(|(file, _)| builtin.contains(*file))
            .map(|(file, (_, root))| (file.clone(), format!("the root {root}")))
            .collect(),
    };
    let mut unread: Vec<&String> = expected
        .iter()
        .filter(|(k, _)| !seen.contains(k))
        .map(|(_, l)| l)
        .collect();
    unread.sort();
    if !unread.is_empty() && !lenient {
        bail!(
            "checkov {framework} ran no check on {}: checkov skips an input it cannot read without \
             reporting a parsing error",
            unread.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
        );
    }
    Ok(raws)
}

// ---- kube-linter ----

fn rendered<'a>(ctx: &'a Ctx<'_>, tool: &str) -> Result<&'a crate::kustomize::Rendered> {
    ctx.k8s
        .ok_or_else(|| anyhow!("[external.{tool}] needs [external.kustomize] to render the cluster"))
}

fn kube_linter(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    no_options("kube-linter", table)?;
    if ctx.k8s_broken {
        return Ok(Vec::new());
    }
    let k8s = rendered(ctx, "kube-linter")?;
    let program = catalog::ready("kube-linter")?.program;
    let config = write(
        &ctx.scratch.join("kube-linter.yaml"),
        "checks:\n  addAllBuiltIn: true\n",
    )?;
    let origin: HashMap<PathBuf, PathBuf> = k8s
        .roots
        .iter()
        .filter(|r| !r.vendored)
        .map(|r| (r.file.clone(), r.kustomization.clone()))
        .collect();
    // Vendored output is schema-checked, not style-linted.
    if origin.is_empty() {
        return Ok(Vec::new());
    }
    let mut empty = true;
    for file in origin.keys() {
        let text = std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        empty &= text.trim().is_empty();
    }
    // kube-linter prints no report for a directory with no object in it.
    if empty {
        return Ok(Vec::new());
    }
    // One directory, one lint context: cross-root checks see the whole cluster.
    let args = vec![
        "lint".into(),
        format!("--config={config}"),
        "--format=json".into(),
        k8s.dir.to_string_lossy().into_owned(),
    ];
    let origin = Arc::new(origin);
    Ok(vec![outside_job(
        "kube-linter",
        "kube-linter".into(),
        ctx,
        program,
        args,
        10,
        Arc::new(move |out: &Output<'_>| parse_kube_linter(out, &origin)),
    )])
}

fn object(kind: &str, namespace: Option<&str>, name: &str) -> String {
    format!("{kind}/{}/{name}", namespace.filter(|n| !n.is_empty()).unwrap_or("-"))
}

fn parse_kube_linter(out: &Output<'_>, origin: &HashMap<PathBuf, PathBuf>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "kube-linter")?;
    let json = json(out, "kube-linter")?;
    let mut raws = Vec::new();
    for r in json["Reports"].as_array().into_iter().flatten() {
        let file = r["Object"]["Metadata"]["FilePath"].as_str().unwrap_or_default();
        let kustomization = origin
            .iter()
            .find(|(f, _)| Path::new(file).file_name() == f.file_name())
            .map(|(_, k)| k.clone())
            .ok_or_else(|| anyhow!("kube-linter reported a file tangle did not render: {file}"))?;
        let o = &r["Object"]["K8sObject"];
        let key = object(
            o["GroupVersionKind"]["Kind"].as_str().unwrap_or("?"),
            o["Namespace"].as_str(),
            o["Name"].as_str().unwrap_or("?"),
        );
        raws.push(raw(
            r["Check"].as_str().unwrap_or("unknown"),
            format!("{key}: {}", r["Diagnostic"]["Message"].as_str().unwrap_or_default()),
            kustomization,
            1,
            1,
        ));
    }
    Ok(raws)
}

// ---- kubeconform ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct KubeconformOptions {
    /// The cluster's Kubernetes version (`1.36.0`): core schemas are that minor's strict ones.
    kubernetes_version: String,
}

fn kubeconform(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o: KubeconformOptions = options("kubeconform", table)?;
    if ctx.k8s_broken {
        return Ok(Vec::new());
    }
    let k8s = rendered(ctx, "kubeconform")?;
    let program = catalog::ready("kubeconform")?.program;
    let cache = catalog::cache_root()?.join("kubeconform");
    std::fs::create_dir_all(&cache)?;
    let mut args = vec![
        "-strict".into(),
        "-output=json".into(),
        format!("-kubernetes-version={}", o.kubernetes_version),
        "-schema-location=default".into(),
        format!(
            "-schema-location={}/{{{{.Group}}}}/{{{{.ResourceKind}}}}_{{{{.ResourceAPIVersion}}}}.json",
            k8s.crd_schemas.display()
        ),
        format!("-cache={}", cache.display()),
        // No strict schema for apiextensions/v1 CustomResourceDefinition is published at any
        // minor; the API server validates CRDs on apply.
        "-skip=CustomResourceDefinition".into(),
    ];
    let origin: HashMap<PathBuf, PathBuf> = k8s
        .roots
        .iter()
        .map(|r| (r.file.clone(), r.kustomization.clone()))
        .collect();
    args.extend(k8s.roots.iter().map(|r| r.file.to_string_lossy().into_owned()));
    let origin = Arc::new(origin);
    Ok(vec![outside_job(
        "kubeconform",
        "kubeconform".into(),
        ctx,
        program,
        args,
        10,
        Arc::new(move |out: &Output<'_>| parse_kubeconform(out, &origin)),
    )])
}

fn parse_kubeconform(out: &Output<'_>, origin: &HashMap<PathBuf, PathBuf>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "kubeconform")?;
    let json = json(out, "kubeconform")?;
    let mut raws = Vec::new();
    let resources = json["resources"].as_array().cloned().unwrap_or_default();
    for r in &resources {
        let code = match r["status"].as_str() {
            Some("statusInvalid") => "invalid",
            Some("statusError") => "error",
            _ => continue,
        };
        let file = r["filename"].as_str().unwrap_or_default();
        let kustomization = origin
            .get(Path::new(file))
            .cloned()
            .ok_or_else(|| anyhow!("kubeconform reported a file tangle did not render: {file}"))?;
        let key = object(
            r["kind"].as_str().unwrap_or("?"),
            None,
            r["name"].as_str().unwrap_or("?"),
        );
        raws.push(raw(
            code,
            format!("{key}: {}", r["msg"].as_str().unwrap_or_default()),
            kustomization,
            1,
            1,
        ));
    }
    Ok(raws)
}

// ---- osv-scanner ----

/// The lockfiles osv-scanner reads, by name. Handing it each one, rather than letting it
/// walk the tree, keeps it to the files git sees: its own walk follows the enclosing
/// repository's ignore rules, and inside a nested worktree it ignores everything.
const LOCKFILES: [&str; 16] = [
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "uv.lock",
    "poetry.lock",
    "Pipfile.lock",
    "pdm.lock",
    "go.mod",
    "Gemfile.lock",
    "composer.lock",
    "pubspec.lock",
    "mix.lock",
    "gradle.lockfile",
];

#[must_use]
pub fn is_lockfile(rel: &Path) -> bool {
    rel.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| LOCKFILES.contains(&n))
}

fn osv_scanner(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    no_options("osv-scanner", table)?;
    let lockfiles = routed(ctx, is_lockfile);
    if lockfiles.is_empty() {
        return ctx.nothing("osv-scanner", "lockfile");
    }
    let program = catalog::ready("osv-scanner")?.program;
    // An empty config replaces any osv-scanner.toml: an ignored advisory is an exemption.
    let config = write(&ctx.scratch.join("osv-scanner.toml"), "")?;
    let mut args = vec![
        "scan".into(),
        "source".into(),
        "--format=json".into(),
        format!("--config={config}"),
    ];
    for l in lockfiles {
        args.push(format!("--lockfile={l}"));
    }
    Ok(vec![outside_job(
        "osv-scanner",
        "osv-scanner".into(),
        ctx,
        program,
        args,
        10,
        Arc::new(parse_osv),
    )])
}

fn parse_osv(out: &Output<'_>) -> Result<Vec<Raw>> {
    // Every lockfile was read and none names a package: nothing can be vulnerable.
    if out.code == Some(128) && out.stderr.contains("No package sources found") {
        return Ok(Vec::new());
    }
    // 127 is both a lockfile it cannot read and osv.dev out of reach; its osv.dev extractor
    // names itself only in the second.
    if out.code == Some(127) && out.stderr.contains("vulnmatch/osvdev") {
        return Err(anyhow::Error::new(Unavailable(format!(
            "osv-scanner cannot reach osv.dev: {}",
            tail(out.stderr, out.stdout)
        ))));
    }
    accept(out, &[0, 1], "osv-scanner")?;
    let json = json(out, "osv-scanner")?;
    let mut raws = Vec::new();
    let mut scanned = 0;
    for result in json["results"].as_array().into_iter().flatten() {
        scanned += 1;
        let source = result["source"]["path"].as_str().unwrap_or_default();
        for p in result["packages"].as_array().into_iter().flatten() {
            let pkg = &p["package"];
            let vulns = p["vulnerabilities"].as_array().cloned().unwrap_or_default();
            for group in p["groups"].as_array().into_iter().flatten() {
                let ids: Vec<&str> = group["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i.as_str())
                    .collect();
                let Some(first) = ids.first() else { continue };
                let summary = vulns
                    .iter()
                    .find(|v| ids.contains(&v["id"].as_str().unwrap_or("")))
                    .and_then(|v| v["summary"].as_str())
                    .unwrap_or("");
                raws.push(raw(
                    *first,
                    format!(
                        "{} {} ({}): {summary}",
                        pkg["name"].as_str().unwrap_or("?"),
                        pkg["version"].as_str().unwrap_or("?"),
                        pkg["ecosystem"].as_str().unwrap_or("?")
                    ),
                    project_path(source, out.cwd, out.root),
                    1,
                    1,
                ));
            }
        }
    }
    if scanned == 0 && out.code == Some(1) {
        bail!("osv-scanner failed: {}", tail(out.stderr, out.stdout));
    }
    Ok(raws)
}

// ---- trufflehog ----

fn trufflehog(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    no_options("trufflehog", table)?;
    let files = routed(ctx, |f| ctx.root.join(f).is_file());
    if files.is_empty() {
        return ctx.nothing("trufflehog", "file");
    }
    let program = catalog::ready("trufflehog")?.program;
    Ok(files
        .chunks(400)
        .enumerate()
        .map(|(i, batch)| {
            // Offline and deterministic: matches are reported whether or not the secret is
            // live, and nothing is sent to the providers to find out.
            let mut args: Vec<String> = [
                "filesystem",
                "--json",
                "--no-update",
                "--no-verification",
                "--no-color",
                "--concurrency=1",
            ]
            .map(String::from)
            .to_vec();
            args.extend(batch.iter().cloned());
            outside_job(
                "trufflehog",
                format!("trufflehog batch {}", i + 1),
                ctx,
                program.clone(),
                args,
                5,
                Arc::new(parse_trufflehog),
            )
        })
        .collect())
}

fn parse_trufflehog(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0], "trufflehog")?;
    let mut raws = Vec::new();
    for line in out.stdout.lines().filter(|l| l.starts_with('{')) {
        let r: serde_json::Value =
            serde_json::from_str(line).with_context(|| "trufflehog printed a line that is not JSON")?;
        let fs = &r["SourceMetadata"]["Data"]["Filesystem"];
        let Some(file) = fs["file"].as_str() else { continue };
        let detector = r["DetectorName"].as_str().unwrap_or("unknown");
        // Never echo the secret itself.
        raws.push(raw(
            detector,
            format!(
                "a possible {detector} secret{}",
                if r["Verified"].as_bool() == Some(true) {
                    " (verified live)"
                } else {
                    ""
                }
            ),
            project_path(file, out.cwd, out.root),
            fs["line"].as_u64().unwrap_or(1),
            1,
        ));
    }
    Ok(raws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osv_scanner_tells_no_packages_from_no_network_from_a_bad_lockfile() {
        let run = |code, stderr| {
            let root = Path::new("/repo");
            parse_osv(&Output {
                code: Some(code),
                stdout: "",
                stderr,
                cwd: root,
                root,
            })
        };
        let none = "found 0 packages\nNo package sources found, --help for usage information.";
        assert_eq!(run(128, none).unwrap().len(), 0);
        assert!(run(128, "something else").is_err());
        let offline = run(
            127,
            "Error during extraction: (extracting as vulnmatch/osvdev) max retries exceeded: attempt 4: request failed",
        )
        .unwrap_err();
        assert!(offline.is::<Unavailable>(), "{offline:#}");
        let malformed = run(
            127,
            "Error during extraction: (extracting as javascript/packagelockjson) package-lock.json: could not extract: invalid character 'b'",
        )
        .unwrap_err();
        assert!(!malformed.is::<Unavailable>(), "{malformed:#}");
    }

    #[test]
    fn checkov_reads_a_workflow_with_an_expression_cancel_in_progress() {
        let text =
            "concurrency:\n  group: g\n  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\njobs: {}\n";
        let copy = checkov_workflow(text);
        assert_eq!(copy.lines().nth(2), Some("  cancel-in-progress: true"));
        assert_eq!(copy.lines().count(), text.lines().count(), "line numbers hold");
        assert_eq!(
            checkov_workflow("cancel-in-progress: false\n"),
            "cancel-in-progress: false\n"
        );
    }

    #[test]
    fn only_a_root_with_a_kind_checkov_checks_must_be_read_by_it() {
        assert!(checkov_reads("apiVersion: v1\nkind: ConfigMap\n"));
        assert!(checkov_reads(
            "apiVersion: v1\nkind: Namespace\n---\napiVersion: apps/v1\nkind: Deployment\n"
        ));
        for unread in [
            "",
            "apiVersion: v1\nkind: Namespace\n",
            "apiVersion: networking.k8s.io/v1\nkind: NetworkPolicy\n",
            "apiVersion: apiextensions.k8s.io/v1\nkind: CustomResourceDefinition\nspec:\n  names:\n    kind: Service\n",
            "apiVersion: serving.knative.dev/v1\nkind: Service\n",
            "apiVersion: keda.sh/v1alpha1\nkind: ScaledJob\n---\napiVersion: secrets.doppler.com/v1alpha1\n",
        ] {
            assert!(!checkov_reads(unread), "{unread}");
        }
    }

    #[test]
    fn workflows_and_actions_are_routed() {
        assert!(!is_workflow_file(Path::new(".github/workflows/sub/x.yml")));
        assert!(!is_workflow_file(Path::new(".github/dependabot.yml")));
        assert!(has_runs("name: x\nruns:\n  using: composite\n"));
        assert!(has_runs("{name: x, runs: {using: node20}}\n") && has_runs("runs:\n  - : {{ x }\n bad\n"));
        assert!(has_runs("runs: { using: node20 }\n") && has_runs("\"runs\" :\n"));
        assert!(!has_runs("jobs:\n  runs: 1\n") && !has_runs("runs-on: x\n"));
        assert!(is_workflow_file(Path::new(".github/workflows/ci.yml")));
        assert!(!is_workflow_file(Path::new(".github/actions/x/action.yml")));
    }
}
