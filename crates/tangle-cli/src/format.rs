//! `tangle format`: write the formatting `tangle check` judges.

use anyhow::{Context, Result, anyhow};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tangle_core::{Project, RuleInfo, covered};
use tangle_external::format::{FORMATTERS, Outcome, Request};

/// `tangle format`: write what Biome, `ruff format` and rustfmt would change, over the files
/// `tangle check` judges (narrowed to `paths` when any are given).
pub fn run(paths: &[PathBuf], path: &Path, config: Option<&Path>) -> Result<ExitCode> {
    let project = Project::open(path, config)?;
    let root = project.root();
    // Every rule `tangle check` would run: building them validates the config as check does, and
    // an exemption counts only when its rules exist, as in check.
    let every: Vec<RuleInfo> = crate::plugins::rules(true, Some(&project), 1, &[])?
        .iter()
        .flat_map(|(_, r)| r.rules())
        .chain(crate::plugins::META_RULES)
        .collect();
    let selection = selection(paths, root)?;
    let rules: Vec<&str> = FORMATTERS.iter().map(|(_, r)| *r).collect();
    let exemptions = tangle_core::exempt::file_exemptions(&project, &rules, &|id| covered(&every, id))?;
    let outcome = tangle_external::format::run(&Request {
        root,
        config: &project.config,
        files: project.files(),
        selection: (!paths.is_empty()).then_some(selection.as_slice()),
        exemptions: &exemptions,
    })?;
    Ok(report(&outcome))
}

/// Each named path, relative to the project root.
fn selection(paths: &[PathBuf], root: &Path) -> Result<Vec<PathBuf>> {
    let canonical_root = root
        .canonicalize()
        .with_context(|| format!("cannot read {}", root.display()))?;
    paths
        .iter()
        .map(|p| {
            let abs = p
                .canonicalize()
                .with_context(|| format!("{}: no such file or directory", p.display()))?;
            abs.strip_prefix(&canonical_root)
                .map(Path::to_path_buf)
                .map_err(|_| anyhow!("{} is outside the project root {}", p.display(), root.display()))
        })
        .collect()
}

/// Print what a run did; exit 2 when a tool failed.
fn report(outcome: &Outcome) -> ExitCode {
    for (_, file) in &outcome.formatted {
        println!("formatted {}", file.display());
    }
    for (file, why) in &outcome.left_alone {
        eprintln!("tangle: format: left {} alone: {why}", file.display());
    }
    let counts: Vec<String> = FORMATTERS
        .iter()
        .map(|(tool, _)| (tool, outcome.formatted.iter().filter(|(t, _)| t == tool).count()))
        .filter(|(_, n)| *n > 0)
        .map(|(tool, n)| format!("{tool} {n}"))
        .collect();
    let by = if counts.is_empty() {
        String::new()
    } else {
        format!(" ({})", counts.join(", "))
    };
    let n = outcome.formatted.len();
    println!("tangle: formatted {n} {}{by}", if n == 1 { "file" } else { "files" });
    for f in &outcome.failures {
        eprintln!("tangle: error: {f}");
    }
    if outcome.failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}
