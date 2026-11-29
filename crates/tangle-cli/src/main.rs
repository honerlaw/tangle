//! `tangle` — dependency and architecture analysis across languages.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use tangle_core::{Language, Project, Rule, RuleInfo, Severity, analyze, output, run_rules};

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
        /// Config file (defaults to `<path>/tangle.toml` when present).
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
            config,
        } => {
            let project = Project::open(&path, config.as_deref())?;
            let rule_set = rules(strict);
            let rule_refs: Vec<&dyn Rule> = rule_set.iter().map(|r| r.as_ref()).collect();
            let infos: Vec<RuleInfo> = rule_refs.iter().flat_map(|r| r.rules()).collect();
            let known: Vec<&str> = rules(true).iter().flat_map(|r| r.rules()).map(|i| i.id).collect();
            project.config.validate(&known)?;
            let graph = analyze(&project, &lang_refs)?;
            let findings = run_rules(&graph, &project.config, &rule_refs);
            let rendered = match format {
                Format::Text => output::text(&graph, &findings),
                Format::Sarif => serde_json::to_string_pretty(&output::sarif(&findings, &infos))?,
                Format::Json => serde_json::to_string_pretty(&output::json(&graph, &findings))?,
            };
            emit(&rendered, out_path)?;
            let failed = findings.iter().any(|f| f.severity == Severity::Error);
            Ok(if failed { ExitCode::from(1) } else { ExitCode::SUCCESS })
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
