//! `tangle import`: the repository's linter and formatter settings, into `tangle.toml`.

use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tangle_core::{Config, Project};
use tangle_external::import::{Outcome, Plan, Read, Row, plan};

/// Import into `config` (default `<path>/tangle.toml`). Rules turned off for some paths become
/// exemptions citing `reason`. With `dry_run`, nothing is written.
pub fn run(path: &Path, config: Option<&Path>, reason: Option<&str>, dry_run: bool) -> Result<ExitCode> {
    // A config that is not there yet is made; `Project::open` reads only one that is.
    if let Some(c) = config.filter(|c| !c.is_file() && path.join("tangle.toml").is_file()) {
        bail!(
            "{} does not exist, and {} does: import into that one",
            c.display(),
            path.join("tangle.toml").display()
        );
    }
    let project = Project::open(path, config.filter(|c| c.is_file()))?;
    let root = project.root();
    if let Some(why) =
        reason.and_then(|r| tangle_core::reason::problem(Some(r), root, &project.config.record_prefixes()))
    {
        bail!("--reason {why}; nothing was written");
    }
    let target = config.map_or_else(|| root.join("tangle.toml"), Path::to_path_buf);
    let plan = plan(&project.config, root, project.files(), reason.is_some())?;
    let before = if target.is_file() {
        std::fs::read_to_string(&target).with_context(|| format!("cannot read {}", target.display()))?
    } else {
        String::new()
    };
    let after = crate::import_doc::edited(&before, &plan, reason)?;
    let synced = checked(&after, root, project.files())?;
    print_rows(&plan.rows);
    let name = target
        .file_name()
        .map_or_else(|| "tangle.toml".into(), |n| n.to_string_lossy());
    let wrote = format!("{} settings and {} exemptions", plan.facts.len(), plan.exemptions.len());
    if plan.rows.is_empty() {
        println!("tangle: import: found no linter or formatter config to import");
    } else if after == before {
        println!("tangle: import: nothing new for {name}");
    } else if dry_run {
        println!("tangle: import: would write {wrote} to {name}");
    } else {
        std::fs::write(&target, &after).with_context(|| format!("cannot write {}", target.display()))?;
        println!("tangle: import: wrote {wrote} to {name}");
    }
    print_next(&plan, &synced);
    Ok(ExitCode::SUCCESS)
}

/// The files `tangle sync` writes under the edited config, once it is known to be valid.
fn checked(text: &str, root: &Path, files: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let config = Config::parse(text).context("the import would make tangle.toml invalid; nothing was written")?;
    tangle_external::from_config(&config, root, files, 1, &[])
        .context("the import would make tangle.toml invalid; nothing was written")?;
    let plan = tangle_external::sync::sync_plan(root, &config, files)?;
    Ok(plan.files.into_iter().map(|(f, _)| f).collect())
}

/// How an outcome reads in the report, and its detail.
fn label(outcome: &Outcome) -> (&'static str, &str) {
    match outcome {
        Outcome::Imported(s) => ("imported", s),
        Outcome::Exempted(s) => ("exempted", s),
        Outcome::NeedsReason(s) => ("needs a reason", s),
        Outcome::AlreadySo(s) => ("already so", s),
        Outcome::Kept(s) => ("kept", s),
        Outcome::NotCarried(s) => ("not carried", s),
    }
}

/// One block per config; settings with the same outcome share an entry.
fn print_rows(rows: &[Row]) {
    let mut sources: Vec<&PathBuf> = Vec::new();
    for r in rows {
        if !sources.contains(&&r.source) {
            sources.push(&r.source);
        }
    }
    for source in sources {
        println!("{}", source.display());
        let mut entries: BTreeMap<&Outcome, BTreeMap<String, Vec<&str>>> = BTreeMap::new();
        for r in rows.iter().filter(|r| &r.source == source) {
            let settings = entries.entry(&r.outcome).or_default();
            settings.entry(r.key.join(".")).or_default().extend(r.item.as_deref());
        }
        for (outcome, settings) in entries {
            let (label, detail) = label(outcome);
            let named: Vec<String> = settings.iter().map(|(key, items)| setting(key, items)).collect();
            println!("  {label:<14}  {}\n  {:<14}    {detail}", named.join("; "), "");
        }
    }
}

/// A setting's name, with the entries of its list the row is about.
fn setting(key: &str, items: &[&str]) -> String {
    match (key, items) {
        ("", []) => "the file".to_string(),
        ("", _) => items.join(", "),
        (_, []) => key.to_string(),
        _ => format!("{key}: {}", items.join(", ")),
    }
}

/// What is left for a person to do.
fn print_next(plan: &Plan, synced: &[PathBuf]) {
    let has = |wanted: &dyn Fn(&Outcome) -> bool| plan.rows.iter().any(|r| wanted(&r.outcome));
    let mut steps = Vec::new();
    if has(&|o| matches!(o, Outcome::NeedsReason(_))) {
        steps.push(
            "To exempt the rules listed as \"needs a reason\", run again with --reason \"<why> (<path of a record>)\"."
                .into(),
        );
    }
    if has(&|o| matches!(o, Outcome::NotCarried(_))) {
        steps.push("Settle what is \"not carried\" while the old configs are still there.".into());
    }
    let (used, kept): (Vec<_>, Vec<_>) = plan.read.iter().partition(|r| r.runs);
    let (replaced, unneeded): (Vec<_>, Vec<_>) = used.iter().partition(|r| r.synced);
    let partial: Vec<&Read> = used.iter().copied().filter(|r| r.partial).collect();
    let listed = |all: &[&Read]| {
        let one = |r: &&Read| match r.table.as_str() {
            "" => r.source.display().to_string(),
            t => format!("`{t}` in {}", r.source.display()),
        };
        all.iter().map(one).collect::<Vec<_>>().join(", ")
    };
    if !replaced.is_empty() {
        steps.push(format!(
            "Delete {}, then run `tangle sync` to write what editors read.",
            listed(&replaced)
        ));
    }
    if !partial.is_empty() {
        steps.push(format!(
            "Before deleting {}, import what its base config sets by hand: the base was not read.",
            listed(&partial)
        ));
    }
    if !kept.is_empty() {
        steps.push(format!(
            "Keep {}: tangle does not run the tool here, so nothing takes its place.",
            listed(&kept)
        ));
    }
    if !unneeded.is_empty() {
        steps.push(format!(
            "tangle does not need {}, and writes nothing in their place: delete them unless something else reads \
them{}.",
            listed(&unneeded),
            if unneeded.iter().any(|r| is_prettier(r)) {
                " (Prettier also formats CSS, JSON and Markdown, which tangle does not)"
            } else {
                ""
            }
        ));
    }
    if !plan.exemptions.is_empty() {
        steps.push("Run `tangle check`, and delete any new exemption it reports as `suppression-unused`.".into());
    }
    if !plan.read.is_empty() {
        steps.push("Run `tangle baseline` to accept the findings that are left for now.".into());
    }
    if !replaced.is_empty() && !synced.is_empty() {
        let files: Vec<String> = synced.iter().map(|f| f.display().to_string()).collect();
        steps.push(format!(
            "To keep the synced files out of git, add these to .gitignore, `git rm --cached` any that are tracked, and \
leave `tangle sync --check` out of CI: {}",
            files.iter().map(|f| format!("/{f}")).collect::<Vec<_>>().join(" ")
        ));
    }
    if !plan.stays.is_empty() && !plan.read.is_empty() {
        steps.push(format!(
            "Keep the ESLint and TypeScript configs committed: tangle reads them where they are ({}).",
            stays(&plan.stays)
        ));
    }
    if !steps.is_empty() {
        println!("\nNext:");
        for (n, s) in steps.iter().enumerate() {
            println!("  {}. {s}", n + 1);
        }
    }
}

fn is_prettier(read: &Read) -> bool {
    read.table == "prettier" || read.source.to_string_lossy().contains(".prettierrc")
}

/// The first few files that stay, and how many more there are.
fn stays(files: &[PathBuf]) -> String {
    const SHOWN: usize = 3;
    let mut out: Vec<String> = files.iter().take(SHOWN).map(|f| f.display().to_string()).collect();
    if files.len() > SHOWN {
        out.push(format!("{} more", files.len() - SHOWN));
    }
    out.join(", ")
}
