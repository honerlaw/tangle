//! `tangle tools`: the outside tools tangle fetches, listed, fetched and verified against the
//! catalog compiled into this binary.

use anyhow::Result;
use clap::Subcommand;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tangle_core::Project;

#[derive(Subcommand)]
pub enum ToolsAction {
    /// Every catalog tool, its pinned version, and what the cache holds.
    List,
    /// Fetch tools into the cache (default: the ones `tangle.toml` enables).
    Fetch {
        /// Tool names; none means every tool the config enables.
        names: Vec<String>,
        /// Every tool in the catalog.
        #[arg(long)]
        all: bool,
        /// Replace a cached copy even when it verifies.
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Check cached tools byte for byte against the catalog. Exits 1 when one is missing or
    /// does not match.
    Verify {
        names: Vec<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

/// The tools a `tools fetch|verify` acts on.
fn tool_names(names: Vec<String>, all: bool, path: &Path, config: Option<PathBuf>) -> Result<Vec<String>> {
    let catalog = tangle_external::catalog::catalog();
    if all {
        return Ok(catalog.tools.keys().cloned().collect());
    }
    if !names.is_empty() {
        for n in &names {
            if !catalog.tools.contains_key(n) {
                anyhow::bail!("`{n}` is not in tangle's tool catalog (`tangle tools list`)");
            }
        }
        return Ok(names);
    }
    let project = Project::open(path, config.as_deref())?;
    let enabled = tangle_external::fetched_tools(&project.config, project.root(), project.files())?;
    if enabled.is_empty() {
        anyhow::bail!("neither tangle.toml nor detection enables a fetched tool: name tools, or pass --all");
    }
    Ok(enabled)
}

pub fn run(action: ToolsAction) -> Result<ExitCode> {
    use tangle_external::catalog::{self, State};
    match action {
        ToolsAction::List => {
            println!("cache: {}", catalog::cache_root()?.display());
            for (name, pin) in &catalog::catalog().tools {
                let state = match catalog::state(name)? {
                    State::Missing => "not fetched".to_string(),
                    State::Verified(source) => format!("verified ({source})"),
                    State::Tampered(why) => format!("DOES NOT MATCH: {why}"),
                };
                println!("{name:<12} {:<9} {state}", pin.version);
            }
            Ok(ExitCode::SUCCESS)
        }
        ToolsAction::Fetch {
            names,
            all,
            force,
            path,
            config,
        } => {
            for name in tool_names(names, all, &path, config)? {
                let pin = &catalog::catalog().tools[&name];
                if !force && matches!(catalog::state(&name)?, State::Verified(_)) {
                    println!("{name} {}: cached and verified", pin.version);
                    continue;
                }
                let source = catalog::fetch(&name)?;
                println!("{name} {}: fetched ({source})", pin.version);
            }
            Ok(ExitCode::SUCCESS)
        }
        ToolsAction::Verify {
            names,
            all,
            path,
            config,
        } => {
            let mut bad = 0;
            for name in tool_names(names, all, &path, config)? {
                let pin = &catalog::catalog().tools[&name];
                match catalog::state(&name)? {
                    State::Verified(source) => println!("{name} {}: verified ({source})", pin.version),
                    State::Missing => {
                        bad += 1;
                        println!("{name} {}: not fetched", pin.version);
                    }
                    State::Tampered(why) => {
                        bad += 1;
                        println!("{name} {}: DOES NOT MATCH the catalog: {why}", pin.version);
                    }
                }
            }
            Ok(if bad == 0 { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
    }
}
