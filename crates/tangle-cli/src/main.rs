//! `tangle` — one conventions engine: import-graph rules, file shape, exemptions and baselines.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tangle_core::baseline::{self, Baseline, Comparison};
use tangle_core::config::Ratchet;
mod format;
mod import;
mod import_doc;
mod import_inline;
mod plugins;
mod tools;

use plugins::{FAMILIES, META_RULES, languages, rules};

use tangle_core::{
    Finding, Language, Project, Rule, RuleInfo, Severity, Workspace, analyze, covered, exempt, output, run_rules,
};

#[derive(Parser)]
#[command(
    name = "tangle",
    version,
    about = "Dependency and architecture analysis across languages"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Analyze a project and report findings. Exits 1 when an error-level finding exists.
    Check {
        /// Project root (defaults to the current directory).
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Write the report to a file instead of stdout.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Treat unresolved imports as findings (`unresolved-import`).
        #[arg(long)]
        strict: bool,
        /// Run only these rule ids, tools or families (`graph`, `unused`, `shape`, `a11y`, `declarative`, `external`), repeatable or comma-separated.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Config file (defaults to `<path>/tangle.toml` when present).
        #[arg(long)]
        config: Option<PathBuf>,
        /// Baseline file (defaults to `<path>/tangle-baseline.json` when present): only new
        /// or worsened findings are reported.
        #[arg(long, conflicts_with = "no_baseline")]
        baseline: Option<PathBuf>,
        /// Ignore any baseline and report every finding.
        #[arg(long)]
        no_baseline: bool,
        /// How many outside tools run at once (default: one per core).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Accept the current findings: write them to a baseline file. With `--lower`, only lower
    /// or drop the entries above what is measured (and the matching ceilings); never add one.
    Baseline {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Baseline file (defaults to `<path>/tangle-baseline.json`).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Lower or drop stale entries only; new and worsened findings stay failing.
        #[arg(long)]
        lower: bool,
        /// Include `unresolved-import` findings.
        #[arg(long)]
        strict: bool,
        /// How many outside tools run at once (default: one per core).
        #[arg(long)]
        jobs: Option<usize>,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Print coupling metrics (per module, directory and package) as JSON.
    Metrics {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Print the dependency graph as JSON.
    Graph {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// List the available rules.
    Rules,
    /// Write the configs of the tools tangle owns (Ruff, ty, Biome, oxlint, clippy, rustfmt) into the repository, from
    /// tangle.toml, so editors run what `tangle check` runs: the same rules, excludes and cited
    /// exemptions.
    Sync {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        /// Write nothing; exit 1 when a synced file is missing or differs.
        #[arg(long)]
        check: bool,
    },
    /// Read the linter and formatter configs the repository has (Ruff, Black, isort, Biome,
    /// Prettier, ty, rustfmt, clippy, actionlint, squawk) and write the settings tangle takes into
    /// tangle.toml.
    ///
    /// Every other setting is listed with why it was not written. Values tangle.toml already has
    /// win. No other file is changed: delete the old configs, then `tangle sync` writes the ones
    /// editors read.
    Import {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Config file to write (defaults to `<path>/tangle.toml`).
        #[arg(long)]
        config: Option<PathBuf>,
        /// Write each rule a config turns off for some paths as an exemption with this reason,
        /// which must cite a record: `"generated code (.minerva/knowledge/x.md)"`.
        #[arg(long)]
        reason: Option<String>,
        /// Print what would be written, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Write the formatting `tangle check` judges: run Biome, `ruff format` and rustfmt, under
    /// the configs tangle writes, over the files whose formatting check reports.
    ///
    /// Only formatting is written: lint fixes, Biome's import sorting and Ruff's `I001` are not,
    /// so `tangle check` can still report those afterwards. Files no tool formats (Markdown, JSON,
    /// a git-ignored or `exclude`d file, a tracked file deleted from the working tree, one a cited
    /// `<tool>/format` exemption covers) are left alone, and only a tool with a file to format is
    /// fetched.
    #[command(
        after_help = "Unlike `tangle check [PATH]`, whose argument is the project root, the arguments here are \
files and directories to format; the root is `--path`.\n\nExamples:\n  tangle format                  # every file check judges\n  tangle format src/app.ts lib/  # only these files, and the files under lib/"
    )]
    Format {
        /// Files and directories to format, relative to the current directory (default: every
        /// file `tangle check` judges for formatting).
        paths: Vec<PathBuf>,
        /// Project root.
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Config file (defaults to `<path>/tangle.toml` when present).
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// The outside tools tangle fetches: list, fetch or verify them against its catalog.
    Tools {
        #[command(subcommand)]
        action: tools::ToolsAction,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Sarif,
    Json,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("tangle: error: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let langs = languages();
    let lang_refs: Vec<&dyn Language> = langs.iter().map(|l| l.as_ref()).collect();
    match cli.command {
        Command::Check {
            path,
            format,
            output: out_path,
            strict,
            only,
            config,
            baseline: baseline_path,
            no_baseline,
            jobs,
        } => {
            let run = check(
                &path,
                config.as_deref(),
                strict,
                &only,
                jobs.unwrap_or_else(default_jobs),
                &lang_refs,
            )?;
            let default = || Some(run.ws.root().join(baseline::DEFAULT_FILE)).filter(|p| p.is_file() && !no_baseline);
            let baseline_path = baseline_path.or_else(default);
            let mut summary = run.summary();
            let findings = match &baseline_path {
                Some(p) => held(&run, p, &mut summary)?,
                None => run.findings.clone(),
            };
            let summary = (!summary.is_empty()).then(|| format!("tangle: {}", summary.join("; ")));
            let ws = &run.ws;
            let infos = &run.infos;
            let rendered = match format {
                Format::Text => {
                    let mut t = output::text(ws.built_graph(), &findings);
                    if let Some(s) = &summary {
                        t.push_str(s);
                        t.push('\n');
                    }
                    t
                }
                Format::Sarif => serde_json::to_string_pretty(&output::sarif(&findings, infos))?,
                Format::Json => serde_json::to_string_pretty(&output::json(ws.built_graph(), &findings))?,
            };
            emit(&rendered, out_path)?;
            if let (Some(s), Format::Sarif | Format::Json) = (&summary, format) {
                eprintln!("{s}");
            }
            let failed = findings.iter().any(|f| f.severity == Severity::Error);
            Ok(if failed { ExitCode::from(1) } else { ExitCode::SUCCESS })
        }
        Command::Baseline {
            path,
            output: out_path,
            lower,
            strict,
            config,
            jobs,
        } => {
            let run = check(
                &path,
                config.as_deref(),
                strict,
                &[],
                jobs.unwrap_or_else(default_jobs),
                &lang_refs,
            )?;
            let out = out_path.unwrap_or_else(|| run.ws.root().join(baseline::DEFAULT_FILE));
            if !lower {
                write_baseline(&run, &out)?;
                return Ok(ExitCode::SUCCESS);
            }
            lower_baseline(&run, &out)
        }
        Command::Metrics { path, config } => {
            let graph = graph(&path, config.as_deref(), &lang_refs)?;
            emit(
                &serde_json::to_string_pretty(&tangle_rules::metrics::compute(&graph))?,
                None,
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Graph { path, config } => {
            let graph = graph(&path, config.as_deref(), &lang_refs)?;
            emit(&serde_json::to_string_pretty(&graph)?, None)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Tools { action } => tools::run(action),
        Command::Format { paths, path, config } => format::run(&paths, &path, config.as_deref()),
        Command::Sync { path, config, check } => sync(&path, config.as_deref(), check, &lang_refs),
        Command::Import {
            path,
            config,
            reason,
            dry_run,
        } => import::run(&path, config.as_deref(), reason.as_deref(), dry_run),
        Command::Rules => list_rules().map(|()| ExitCode::SUCCESS),
    }
}

/// One `tangle check` run: the workspace, the findings after permanent exemptions, and which
/// rules ran.
struct Run<'a> {
    ws: Workspace<'a>,
    findings: Vec<Finding>,
    infos: Vec<RuleInfo>,
    exempted: usize,
    /// What the rules say about how much of them ran.
    notes: Vec<String>,
    /// Rule-id prefixes the run left unchecked, wholly or in part.
    unjudged: Vec<String>,
    /// The findings, not exempted, that say so.
    incomplete: Vec<Finding>,
}

impl Run<'_> {
    /// What the summary line says before the baseline: what the config left out, what was
    /// exempted, and what that hides.
    fn summary(&self) -> Vec<String> {
        let mut summary = self.notes.clone();
        if self.exempted > 0 {
            summary.push(format!("{} findings exempted permanently", self.exempted));
        }
        let unchecked: Vec<&str> = self.unjudged.iter().map(|p| p.trim_end_matches('/')).collect();
        if self.incomplete.is_empty() && !unchecked.is_empty() {
            // The finding that says so is exempted: a clean result must not hide it.
            summary.push(format!("not fully checked: {}", unchecked.join(", ")));
        }
        summary
    }

    fn selected(&self, id: &str) -> bool {
        covered(&self.infos, id)
    }

    /// Whether the run checked all that `id` covers, so that a missing finding means a fixed one.
    fn judged(&self, id: &str) -> bool {
        self.selected(id) && !left_unchecked(&self.unjudged, id)
    }

    /// Compare with a baseline, holding only the entries of rules that ran. An entry of a rule
    /// the run left unchecked still accepts its finding, but is never stale.
    fn compare(&self, b: &Baseline) -> Comparison {
        let mut held = b.clone();
        held.findings.retain(|e| self.selected(&e.rule_id));
        let mut cmp = held.compare(self.findings.clone(), self.ws.config().baseline.ratchet);
        cmp.stale.retain(|s| self.judged(&s.entry.rule_id));
        cmp.fixed.retain(|e| self.judged(&e.rule_id));
        cmp
    }

    fn ceiling_findings(&self, b: &Baseline) -> Vec<Finding> {
        let ceilings = self
            .ws
            .config()
            .baseline
            .ceiling
            .iter()
            .filter(|(rule, _)| self.selected(rule))
            .map(|(r, c)| (r.clone(), *c))
            .collect();
        let file = self
            .ws
            .project()
            .config_file()
            .unwrap_or(std::path::Path::new("tangle.toml"));
        b.ceiling_findings(&ceilings, file)
    }
}

/// The import graph of the project at `path`.
fn graph(
    path: &std::path::Path,
    config: Option<&std::path::Path>,
    langs: &[&dyn Language],
) -> Result<tangle_core::Graph> {
    analyze(&Project::open(path, config)?, langs)
}

/// `tangle rules`.
fn list_rules() -> Result<()> {
    let plugins = rules(true, None, 1, &[])?;
    let infos: Vec<RuleInfo> = plugins.iter().flat_map(|(_, r)| r.rules()).chain(META_RULES).collect();
    let width = infos.iter().map(|i| i.id.len()).max().unwrap_or(0);
    for info in infos {
        println!(
            "{:<width$} {:<8} {}",
            info.id,
            format!("{:?}", info.default_severity).to_lowercase(),
            info.summary
        );
    }
    Ok(())
}

/// The findings the baseline does not accept, and its own; what it did accept goes into `summary`.
fn held(run: &Run<'_>, path: &std::path::Path, summary: &mut Vec<String>) -> Result<Vec<Finding>> {
    let old = Baseline::load(path)?;
    let cmp = run.compare(&old);
    summary.push(format!(
        "{} findings accepted by the baseline {}",
        cmp.baselined,
        path.display()
    ));
    if run.ws.config().baseline.ratchet == Ratchet::Lenient && !cmp.fixed.is_empty() {
        summary.push(format!(
            "{} baselined findings are fixed (run `tangle baseline` to refresh it)",
            cmp.fixed.len()
        ));
    }
    let mut reported = cmp.reported.clone();
    if run.selected(baseline::RULE.id) {
        reported.extend(cmp.stale_findings());
        reported.extend(run.ceiling_findings(&old));
    }
    Ok(reported)
}

/// `tangle baseline --lower`: lower or drop entries, never add or raise one.
fn lower_baseline(run: &Run<'_>, out: &std::path::Path) -> Result<ExitCode> {
    let old = Baseline::load(out)?;
    let cmp = run.compare(&old);
    let b = old.lowered(&cmp.stale);
    b.save(out)?;
    println!(
        "tangle: lowered {} entries in {} ({} left)",
        cmp.stale.len(),
        out.display(),
        b.findings.len()
    );
    lower_ceilings(&run.ws, &b)?;
    for f in &cmp.reported {
        eprintln!("{}: {}: {}", f.location.file.display(), f.rule_id, f.message);
    }
    if cmp.reported.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!(
        "tangle: {} findings are new or worsened: `--lower` never adds or raises an entry",
        cmp.reported.len()
    );
    Ok(ExitCode::from(1))
}

/// `tangle baseline`: accept every finding of a run that checked everything it should have.
fn write_baseline(run: &Run<'_>, out: &std::path::Path) -> Result<()> {
    // What could not be checked is never accepted debt.
    if !run.incomplete.is_empty() {
        for f in &run.incomplete {
            eprintln!("{}: {}: {}", f.location.file.display(), f.rule_id, f.message);
        }
        anyhow::bail!("no baseline written: some checks did not run, so what they would find is unknown");
    }
    let mut b = Baseline::from_findings(&run.findings);
    if out.is_file() {
        let old = Baseline::load(out)?;
        b = b
            .with_reasons_from(&old)
            .with_entries_from(&old, &|id| left_unchecked(&run.unjudged, id));
    }
    b.save(out)?;
    println!("tangle: wrote {} entries to {}", b.findings.len(), out.display());
    print_totals(&b);
    Ok(())
}

fn left_unchecked(unjudged: &[String], id: &str) -> bool {
    unjudged.iter().any(|p| id.starts_with(p.as_str()))
}

/// `tangle sync`: write (or, with `check`, compare) every synced config.
fn sync(
    path: &std::path::Path,
    config: Option<&std::path::Path>,
    check: bool,
    langs: &[&dyn Language],
) -> Result<ExitCode> {
    let project = Project::open(path, config)?;
    // Validates each `[external.<tool>]` table before anything is written.
    tangle_external::from_config(&project.config, project.root(), project.files(), 1, &[])?;
    let cfg = project.config.clone();
    let ws = Workspace::new(project, langs.to_vec());
    let root = ws.root();
    let plan = tangle_external::sync::sync_plan(root, &cfg, ws.files())?;
    if plan.files.is_empty() {
        eprintln!(
            "tangle: sync: neither tangle.toml nor detection enables a tool tangle owns (ruff, ty, biome, oxlint, clippy, rustfmt)"
        );
    }
    let mut stale = 0;
    for (rel, text) in &plan.files {
        let file = root.join(rel);
        let same = std::fs::read_to_string(&file).is_ok_and(|t| &t == text);
        let shown = rel.to_string_lossy().replace('\\', "/");
        if same {
            continue;
        }
        stale += 1;
        if check {
            println!("{shown}: differs from what `tangle sync` writes");
        } else {
            std::fs::write(&file, text).with_context(|| format!("cannot write {}", file.display()))?;
            println!("wrote {shown}");
        }
    }
    for (g, tool) in &plan.inexpressible_excludes {
        eprintln!(
            "tangle: sync: left out the exclude {g:?}: {tool} cannot express it (`tangle check` reports it as external-config)"
        );
    }
    for (tool, e) in &plan.inexpressible {
        eprintln!(
            "tangle: sync: left out the exemption of `{tool}/{}` for {:?}: {tool} cannot express it (`tangle check` reports it as external-config)",
            e.code, e.glob
        );
    }
    Ok(if check && stale > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Open the workspace at `path`, run the rules and apply permanent exemptions.
fn check<'a>(
    path: &std::path::Path,
    config: Option<&std::path::Path>,
    strict: bool,
    only: &[String],
    jobs: usize,
    langs: &[&'a dyn Language],
) -> Result<Run<'a>> {
    let project = Project::open(path, config)?;
    let all = rules(true, Some(&project), jobs, &[])?;
    let all_infos: Vec<(&str, RuleInfo)> = all
        .iter()
        .flat_map(|(family, r)| r.rules().into_iter().map(move |i| (*family, i)))
        .chain(META_RULES.iter().map(|i| ("meta", *i)))
        .collect();
    // `--only` names a family, a rule id, or a tool (`eslint` for its `eslint/` checks).
    let names = |i: &RuleInfo, o: &str| o == i.id || o == i.id.trim_end_matches('/');
    let left_out = |r: &dyn Rule, o: &str| r.left_out().contains(&o.trim_end_matches('/'));
    for o in only {
        let known = all_infos.iter().any(|(_, i)| names(i, o)) || all.iter().any(|(_, r)| left_out(r.as_ref(), o));
        if !FAMILIES.contains(&o.as_str()) && !known {
            let ids: Vec<&str> = all_infos.iter().map(|(_, i)| i.id).collect();
            anyhow::bail!(
                "--only: unknown rule id or family `{o}` (families: {}; rules: {})",
                FAMILIES.join(", "),
                ids.join(", ")
            );
        }
    }
    // Exemption and baseline findings always run: they judge only the rules that ran.
    let selected = |family: &str, i: &RuleInfo| {
        family == "meta" || only.is_empty() || only.iter().any(|o| o == family || names(i, o))
    };
    let infos: Vec<RuleInfo> = all_infos
        .iter()
        .filter(|(family, i)| selected(family, i))
        .map(|(_, i)| *i)
        .collect();
    let rule_set: Vec<(&str, Box<dyn Rule>)> = rules(
        strict || only.iter().any(|o| o == "unresolved-import"),
        Some(&project),
        jobs,
        only,
    )?
    .into_iter()
    .filter(|(family, r)| r.rules().iter().any(|i| selected(family, i)) || only.iter().any(|o| left_out(r.as_ref(), o)))
    .collect();
    let rule_refs: Vec<&dyn Rule> = rule_set.iter().map(|(_, r)| r.as_ref()).collect();
    // Only the built-in rules take a `[rules.<id>]` section.
    let known: Vec<(&str, &[&str])> = all_infos
        .iter()
        .filter(|(f, _)| matches!(*f, "graph" | "unused" | "shape" | "a11y"))
        .map(|(_, i)| (i.id, i.options))
        .collect();
    project.config.validate(&known)?;
    let ws = Workspace::new(project, langs.to_vec());
    let mut findings = run_rules(&ws, &rule_refs)?;
    // A selected linter that reads the cluster did not run: that is said whatever `--only` names.
    let mut infos = infos;
    let build = tangle_external::BUILD;
    if findings.iter().any(|f| f.rule_id == build.id) && !covered(&infos, build.id) {
        infos.push(build);
    }
    let is_selected = |id: &str| covered(&infos, id);
    findings.retain(|f| is_selected(&f.rule_id));
    let left = |findings: &[Finding]| -> Vec<String> { rule_refs.iter().flat_map(|r| r.unjudged(findings)).collect() };
    let unjudged = left(&findings);
    let every: Vec<RuleInfo> = all_infos.iter().map(|(_, i)| *i).collect();
    let complete = |id: &str| is_selected(id) && !left_unchecked(&unjudged, id);
    let outcome = exempt::apply(
        ws.project(),
        findings,
        &|id| covered(&every, id),
        &is_selected,
        &complete,
    )?;
    let mut findings = outcome.kept;
    let incomplete: Vec<Finding> = findings
        .iter()
        .filter(|f| !left(std::slice::from_ref(f)).is_empty())
        .cloned()
        .collect();
    findings.extend(outcome.problems.into_iter().filter(|f| is_selected(&f.rule_id)));
    findings.sort_by(|a, b| {
        (&a.location.file, a.location.span, &a.rule_id).cmp(&(&b.location.file, b.location.span, &b.rule_id))
    });
    Ok(Run {
        ws,
        findings,
        infos,
        exempted: outcome.exempted,
        notes: rule_refs.iter().flat_map(|r| r.notes()).collect(),
        unjudged,
        incomplete,
    })
}

/// Print each rule's entry total, for `[baseline.ceiling]`.
fn print_totals(b: &Baseline) {
    for (rule, total) in b.totals() {
        println!("  {rule}: {total}");
    }
}

/// Lower each `[baseline.ceiling]` value in the config file to its rule's new total, keeping
/// the file's formatting. A ceiling is never raised.
fn lower_ceilings(ws: &Workspace<'_>, b: &Baseline) -> Result<()> {
    let ceilings = &ws.config().baseline.ceiling;
    if ceilings.is_empty() {
        return Ok(());
    }
    let Some(rel) = ws.project().config_file() else {
        return Ok(());
    };
    let path = ws.root().join(rel);
    let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("invalid {}", path.display()))?;
    let totals = b.totals();
    let mut changed = false;
    if let Some(table) = doc
        .get_mut("baseline")
        .and_then(|t| t.get_mut("ceiling"))
        .and_then(|t| t.as_table_like_mut())
    {
        for (rule, &ceiling) in ceilings {
            let total = totals.get(rule).copied().unwrap_or(0);
            if total < ceiling
                && let Some(item) = table.get_mut(rule)
            {
                let decor = item.as_value().map(|v| v.decor().clone());
                *item = toml_edit::value(total as i64);
                if let (Some(d), Some(v)) = (decor, item.as_value_mut()) {
                    *v.decor_mut() = d;
                }
                println!("tangle: lowered [baseline.ceiling] {rule} from {ceiling} to {total}");
                changed = true;
            }
        }
    }
    if changed {
        std::fs::write(&path, doc.to_string()).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

/// One job per core by default.
fn default_jobs() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

fn emit(text: &str, path: Option<PathBuf>) -> Result<()> {
    match path {
        Some(p) => std::fs::write(&p, text).with_context(|| format!("cannot write {}", p.display())),
        None => {
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(text.as_bytes())?;
            if !text.ends_with('\n') {
                stdout.write_all(b"\n")?;
            }
            Ok(())
        }
    }
}
