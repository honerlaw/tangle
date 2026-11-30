//! `tangle` — dependency and architecture analysis across languages.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tangle_core::baseline::{self, Baseline};
use tangle_core::{Finding, Language, Project, Rule, RuleInfo, Severity, Workspace, analyze, output, run_rules};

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
        /// Run only these rule ids (repeatable, or comma-separated).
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
    },
    /// Accept the current findings: write them to a baseline file.
    Baseline {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Baseline file (defaults to `<path>/tangle-baseline.json`).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Include `unresolved-import` findings.
        #[arg(long)]
        strict: bool,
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
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Sarif,
    Json,
}

fn languages() -> Vec<Box<dyn Language>> {
    vec![
        Box::new(tangle_lang_rust::RustLanguage),
        Box::new(tangle_lang_typescript::TypeScriptLanguage),
        Box::new(tangle_lang_python::PythonLanguage),
    ]
}

fn rules(strict: bool) -> Vec<Box<dyn Rule>> {
    let mut rules = tangle_rules::default_rules();
    if strict {
        rules.push(Box::new(tangle_rules::UnresolvedImports));
    }
    rules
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
        } => {
            let (ws, findings, infos) = check(&path, config.as_deref(), strict, &only, &lang_refs)?;
            let baseline_path = match baseline_path {
                Some(p) => Some(p),
                None if no_baseline => None,
                None => Some(ws.root().join(baseline::DEFAULT_FILE)).filter(|p| p.is_file()),
            };
            let (findings, summary) = match &baseline_path {
                Some(p) => {
                    let cmp = Baseline::load(p)?.compare(findings);
                    let mut summary = format!(
                        "tangle: {} findings accepted by the baseline {}",
                        cmp.baselined,
                        p.display()
                    );
                    if !cmp.fixed.is_empty() {
                        summary.push_str(&format!(
                            "; {} baselined findings are fixed (run `tangle baseline` to refresh it)",
                            cmp.fixed.len()
                        ));
                    }
                    (cmp.reported, Some(summary))
                }
                None => (findings, None),
            };
            let rendered = match format {
                Format::Text => {
                    let mut t = output::text(ws.built_graph(), &findings);
                    if let Some(s) = &summary {
                        t.push_str(s);
                        t.push('\n');
                    }
                    t
                }
                Format::Sarif => serde_json::to_string_pretty(&output::sarif(&findings, &infos))?,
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
            strict,
            config,
        } => {
            let (ws, findings, _) = check(&path, config.as_deref(), strict, &[], &lang_refs)?;
            let out = out_path.unwrap_or_else(|| ws.root().join(baseline::DEFAULT_FILE));
            let b = Baseline::from_findings(&findings);
            b.save(&out)?;
            println!("tangle: wrote {} findings to {}", b.findings.len(), out.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Metrics { path, config } => {
            let project = Project::open(&path, config.as_deref())?;
            let graph = analyze(&project, &lang_refs)?;
            emit(
                &serde_json::to_string_pretty(&tangle_rules::metrics::compute(&graph))?,
                None,
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Graph { path, config } => {
            let project = Project::open(&path, config.as_deref())?;
            let graph = analyze(&project, &lang_refs)?;
            emit(&serde_json::to_string_pretty(&graph)?, None)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Rules => {
            for rule in rules(true) {
                for info in rule.rules() {
                    println!(
                        "{:<20} {:<8} {}",
                        info.id,
                        format!("{:?}", info.default_severity).to_lowercase(),
                        info.summary
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Open the workspace at `path` and run the rules.
fn check<'a>(
    path: &std::path::Path,
    config: Option<&std::path::Path>,
    strict: bool,
    only: &[String],
    langs: &[&'a dyn Language],
) -> Result<(Workspace<'a>, Vec<Finding>, Vec<RuleInfo>)> {
    let project = Project::open(path, config)?;
    let all_ids: Vec<&str> = rules(true).iter().flat_map(|r| r.rules()).map(|i| i.id).collect();
    if let Some(bad) = only.iter().find(|id| !all_ids.contains(&id.as_str())) {
        anyhow::bail!("--only: unknown rule id `{bad}` (known: {})", all_ids.join(", "));
    }
    let selected = |id: &str| only.is_empty() || only.iter().any(|o| o == id);
    let rule_set: Vec<Box<dyn Rule>> = rules(strict || only.iter().any(|o| o == "unresolved-import"))
        .into_iter()
        .filter(|r| r.rules().iter().any(|i| selected(i.id)))
        .collect();
    let rule_refs: Vec<&dyn Rule> = rule_set.iter().map(|r| r.as_ref()).collect();
    let infos: Vec<RuleInfo> = rule_refs
        .iter()
        .flat_map(|r| r.rules())
        .filter(|i| selected(i.id))
        .collect();
    let known: Vec<(&str, &[&str])> = rules(true)
        .iter()
        .flat_map(|r| r.rules())
        .map(|i| (i.id, i.options))
        .collect();
    project.config.validate(&known)?;
    let ws = Workspace::new(project, langs.to_vec());
    let mut findings = run_rules(&ws, &rule_refs)?;
    findings.retain(|f| selected(&f.rule_id));
    Ok((ws, findings, infos))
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
