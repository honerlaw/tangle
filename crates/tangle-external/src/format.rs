//! `tangle format`: the formatters tangle owns (Biome, `ruff format`, rustfmt), written rather
//! than checked, under the run configs `tangle check` uses, over exactly the files whose
//! formatting `tangle check` judges:
//!
//! - Biome: the workspace's JavaScript and TypeScript files;
//! - Ruff: the workspace's Python files;
//! - rustfmt: the files `cargo fmt --all --check` reports under each rustfmt root, kept when they
//!   are workspace files (rustfmt formats what cargo's targets reach, not a file list).
//!
//! The workspace is `tangle check`'s: git's tracked and untracked-but-not-ignored files, less a
//! tracked file deleted from the working tree and tangle's `exclude`. A file a cited exemption of
//! `<tool>/format` covers is left alone. Only a tool with a file to format is fetched.
//!
//! rustfmt formats each file through stdin, with the edition `cargo metadata` gives its target,
//! so naming `src/main.rs` never reaches the modules it declares.

use crate::owned::{self, Form};
use crate::tools::{Output, project_path};
use crate::{biome, catalog, detect, install, ruff, rust};
use anyhow::{Context, Result, anyhow, bail};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tangle_core::Config;
use tangle_core::exempt::FileExemptions;

/// The formatters `tangle format` runs, in order, with the rule id their formatting findings use.
pub const FORMATTERS: &[(&str, &str)] = &[
    ("biome", "biome/format"),
    ("ruff", "ruff/format"),
    ("rustfmt", "rustfmt/format"),
];

/// What one `tangle format` run asks for.
pub struct Request<'a> {
    pub root: &'a Path,
    /// The project config, before detection.
    pub config: &'a Config,
    /// The workspace's files, project-relative and sorted (`Project::files`).
    pub files: &'a [PathBuf],
    /// Project-relative files and directories to format within; `None` for everything.
    pub selection: Option<&'a [PathBuf]>,
    pub exemptions: &'a FileExemptions,
}

/// What a run did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Each file whose bytes changed, with the tool that changed it, in run order.
    pub formatted: Vec<(&'static str, PathBuf)>,
    /// A tool's failure (a file it cannot parse, a crash): the run goes on with the others.
    pub failures: Vec<String>,
    /// Named files left alone, each with why.
    pub left_alone: Vec<(PathBuf, String)>,
}

fn is_biome(rel: &Path) -> bool {
    rel.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| biome::EXTENSIONS.contains(&e))
}

fn is_python(rel: &Path) -> bool {
    matches!(rel.extension().and_then(|e| e.to_str()), Some("py" | "pyi"))
}

fn is_rust(rel: &Path) -> bool {
    rel.extension().is_some_and(|e| e == "rs")
}

/// Whether `rel` is under a selected path (a file selects itself, a directory what it holds).
fn selected(selection: Option<&[PathBuf]>, rel: &Path) -> bool {
    selection.is_none_or(|s| s.iter().any(|p| p.as_os_str().is_empty() || rel.starts_with(p)))
}

/// Format what `req` selects.
///
/// # Errors
///
/// When a tool's section is malformed, a tool cannot be fetched or located, or a config cannot
/// be written. A tool that runs and fails is an [`Outcome::failures`] entry instead.
pub fn run(req: &Request<'_>) -> Result<Outcome> {
    let config = detect::resolve(req.config, req.root, req.files)?.config;
    let mut out = Outcome::default();
    if let Some(table) = config.external.get("biome") {
        biome::scope(table)?;
        let files = pick(req, "biome/format", is_biome);
        if !files.is_empty() {
            format_biome(req, &config, table, &files, &mut out)?;
        }
    }
    if let Some(table) = config.external.get("ruff") {
        ruff::scope(table)?;
        let files = pick(req, "ruff/format", is_python);
        if !files.is_empty() {
            format_ruff(req, &config, table, &files, &mut out)?;
        }
    }
    if let Some(table) = config.external.get("rustfmt") {
        let scope = rust::rustfmt_scope(table)?;
        // Nothing selected for rustfmt: cargo need not run.
        if !pick(req, "rustfmt/format", is_rust).is_empty() {
            let file = owned::run_config("rustfmt.toml", &rust::rustfmt_config(table, Form::Run)?)?;
            for r in &scope {
                rustfmt_root(req, r, &file, &mut out)?;
            }
        }
    }
    out.left_alone = named_but_left_alone(req, &config);
    Ok(out)
}

/// The workspace files of one kind a run selects, less those a cited exemption of `rule` covers.
fn pick(req: &Request<'_>, rule: &str, kind: fn(&Path) -> bool) -> Vec<PathBuf> {
    req.files
        .iter()
        .filter(|f| kind(f) && selected(req.selection, f) && !req.exemptions.covers(rule, f))
        .cloned()
        .collect()
}

fn format_biome(
    req: &Request<'_>,
    config: &Config,
    table: &toml::Table,
    files: &[PathBuf],
    out: &mut Outcome,
) -> Result<()> {
    let deps = biome::dependencies(req.root, req.files);
    let tsc = config.external.contains_key("tsc");
    let text = biome::config(table, &deps, tsc, &config.exclude, &[], Form::Run)?;
    let file = owned::run_config("biome.json", &text)?;
    let program = catalog::ready("biome")?.program;
    let head = [
        "format".to_string(),
        "--write".into(),
        format!("--config-path={}", file.to_string_lossy()),
        "--no-errors-on-unmatched".into(),
        "--colors=off".into(),
        "--".into(),
    ];
    batch(req.root, "biome", &program, &head, files, 500, out)
}

fn format_ruff(
    req: &Request<'_>,
    config: &Config,
    table: &toml::Table,
    files: &[PathBuf],
    out: &mut Outcome,
) -> Result<()> {
    let text = ruff::config(req.root, req.files, table, &config.exclude, &[], Form::Run)?;
    let file = owned::run_config("ruff.toml", &text)?;
    let program = catalog::ready("ruff")?.program;
    let head = [
        "format".to_string(),
        "--config".into(),
        file.to_string_lossy().into_owned(),
        "--".into(),
    ];
    batch(req.root, "ruff", &program, &head, files, 2000, out)
}

/// Each named file `tangle format` leaves alone, with why.
fn named_but_left_alone(req: &Request<'_>, config: &Config) -> Vec<(PathBuf, String)> {
    req.selection
        .unwrap_or_default()
        .iter()
        .filter(|p| req.root.join(p).is_file())
        .filter_map(|p| left_alone(req, config, p).map(|why| (p.clone(), why)))
        .collect()
}

/// Why a named file is not one `tangle format` formats, or `None` when it is.
fn left_alone(req: &Request<'_>, config: &Config, rel: &Path) -> Option<String> {
    let tool = if is_biome(rel) {
        "biome"
    } else if is_python(rel) {
        "ruff"
    } else if is_rust(rel) {
        "rustfmt"
    } else {
        return Some("`tangle check` does not judge its formatting".into());
    };
    if !req.files.iter().any(|f| f == rel) {
        return Some("not a workspace file (git-ignored, or matched by tangle's `exclude`)".into());
    }
    if !config.external.contains_key(tool) {
        return Some(format!("{tool} is not enabled"));
    }
    let rule = format!("{tool}/format");
    req.exemptions
        .covers(&rule, rel)
        .then(|| format!("a cited exemption of `{rule}` covers it"))
}

/// Run `program head… -- chunk` over `files` in chunks, recording which files changed.
fn batch(
    root: &Path,
    tool: &'static str,
    program: &Path,
    head: &[String],
    files: &[PathBuf],
    size: usize,
    out: &mut Outcome,
) -> Result<()> {
    let names: Vec<String> = files.iter().map(|f| crate::tools::slash(f)).collect();
    for chunk in owned::chunks(&names, size) {
        let before: Vec<Option<Vec<u8>>> = chunk.iter().map(|f| std::fs::read(root.join(f)).ok()).collect();
        let mut cmd = Command::new(program);
        cmd.args(head).args(&chunk).current_dir(root).stdin(Stdio::null());
        crate::scrub(&mut cmd);
        let run = cmd
            .output()
            .map_err(|e| anyhow!("cannot run {}: {e}", program.display()))?;
        for (f, old) in chunk.iter().zip(before) {
            if old.is_some() && std::fs::read(root.join(f)).ok() != old {
                out.formatted.push((tool, PathBuf::from(f)));
            }
        }
        if !run.status.success() {
            out.failures.push(format!(
                "{tool} format exited with {}: {}",
                run.status.code().map_or("a signal".into(), |c| c.to_string()),
                crate::tools::tail(
                    &String::from_utf8_lossy(&run.stderr),
                    &String::from_utf8_lossy(&run.stdout)
                )
            ));
        }
    }
    Ok(())
}

/// One rustfmt root: the files `cargo fmt --check` reports, each formatted through stdin.
fn rustfmt_root(req: &Request<'_>, rel_root: &str, config_file: &Path, out: &mut Outcome) -> Result<()> {
    let cwd = crate::tools::dir(req.root, "rustfmt", rel_root)?;
    let found = install::cargo(req.root, &cwd, "fmt")?;
    let config_path = config_file.to_string_lossy().into_owned();
    let mut cmd = Command::new(&found.program);
    cmd.args(&found.prefix)
        .args(["--all", "--check", "--", "--config-path", &config_path])
        .current_dir(&cwd)
        .stdin(Stdio::null());
    crate::scrub(&mut cmd);
    let run = cmd.output().context("cannot run cargo fmt")?;
    let (stdout, stderr) = (
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
    let raws = crate::tools::parse_rustfmt(&Output {
        code: run.status.code(),
        stdout: &stdout,
        stderr: &stderr,
        cwd: &cwd,
        root: req.root,
    })?;
    let mut files: Vec<PathBuf> = raws
        .into_iter()
        .map(|r| r.file)
        .filter(|f| {
            req.files.binary_search(f).is_ok()
                && selected(req.selection, f)
                && !req.exemptions.covers("rustfmt/format", f)
        })
        .collect();
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Ok(());
    }
    let editions = Editions::read(&cwd, req.root)?;
    for f in files {
        let edition = editions.of(&f);
        match rustfmt_file(&req.root.join(&f), &cwd, edition, &config_path) {
            Ok(true) => out.formatted.push(("rustfmt", f)),
            Ok(false) => {}
            Err(e) => out.failures.push(format!("rustfmt {}: {e:#}", f.display())),
        }
    }
    Ok(())
}

/// Format one file through stdin; whether it changed.
fn rustfmt_file(path: &Path, cwd: &Path, edition: &str, config_path: &str) -> Result<bool> {
    let text = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut cmd = Command::new("rustfmt");
    cmd.args(["--edition", edition, "--config-path", config_path, "--emit", "stdout"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::scrub(&mut cmd);
    let mut child = cmd.spawn().context("cannot run rustfmt")?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(&text)
        .context("cannot write to rustfmt")?;
    let run = child.wait_with_output().context("rustfmt did not finish")?;
    if !run.status.success() {
        bail!(
            "rustfmt exited with {}: {}",
            run.status.code().map_or("a signal".into(), |c| c.to_string()),
            crate::tools::tail(
                &String::from_utf8_lossy(&run.stderr),
                &String::from_utf8_lossy(&run.stdout)
            )
        );
    }
    if run.stdout == text {
        return Ok(false);
    }
    std::fs::write(path, &run.stdout).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(true)
}

/// Each target's and package's edition, as cargo resolves it (`edition.workspace = true`,
/// virtual workspaces, a target's own `edition`), keyed by project-relative directory.
struct Editions {
    targets: BTreeMap<PathBuf, String>,
    packages: BTreeMap<PathBuf, String>,
}

impl Editions {
    fn read(cwd: &Path, root: &Path) -> Result<Self> {
        let run = Command::new("cargo")
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(cwd)
            .stdin(Stdio::null())
            .output()
            .context("cannot run cargo metadata")?;
        if !run.status.success() {
            bail!(
                "cargo metadata failed in {}: {}",
                cwd.display(),
                crate::tools::tail(&String::from_utf8_lossy(&run.stderr), "")
            );
        }
        let meta: serde_json::Value = serde_json::from_slice(&run.stdout).context("cargo metadata printed no JSON")?;
        let dir_of = |file: &str| -> PathBuf {
            project_path(file, cwd, root)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        };
        let mut targets = BTreeMap::new();
        let mut packages = BTreeMap::new();
        for p in meta["packages"].as_array().into_iter().flatten() {
            if let (Some(m), Some(e)) = (p["manifest_path"].as_str(), p["edition"].as_str()) {
                packages.insert(dir_of(m), e.to_string());
            }
            for t in p["targets"].as_array().into_iter().flatten() {
                if let (Some(s), Some(e)) = (t["src_path"].as_str(), t["edition"].as_str()) {
                    targets.entry(dir_of(s)).or_insert_with(|| e.to_string());
                }
            }
        }
        Ok(Self { targets, packages })
    }

    /// The edition of the target whose source directory is `rel`'s deepest ancestor, else the
    /// package's, else Cargo's default.
    fn of(&self, rel: &Path) -> &str {
        fn deepest<'m>(map: &'m BTreeMap<PathBuf, String>, rel: &Path) -> Option<&'m String> {
            rel.ancestors().skip(1).find_map(|a| map.get(a))
        }
        deepest(&self.targets, rel)
            .or_else(|| deepest(&self.packages, rel))
            .map_or("2015", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_takes_files_and_directories() {
        let sel = [PathBuf::from("src/a.ts"), PathBuf::from("lib")];
        assert!(selected(Some(&sel), Path::new("src/a.ts")));
        assert!(selected(Some(&sel), Path::new("lib/x/y.py")));
        assert!(!selected(Some(&sel), Path::new("src/b.ts")));
        assert!(!selected(Some(&sel), Path::new("library/z.ts")));
        assert!(selected(Some(&[PathBuf::new()]), Path::new("any/file.rs")));
        assert!(selected(None, Path::new("any/file.rs")));
    }

    #[test]
    fn a_file_takes_its_targets_edition_before_its_packages() {
        let e = Editions {
            targets: [
                (PathBuf::from("app/src"), "2024".to_string()),
                (PathBuf::from("app/examples"), "2021".to_string()),
            ]
            .into(),
            packages: [(PathBuf::from("app"), "2024".to_string())].into(),
        };
        assert_eq!(e.of(Path::new("app/src/deep/mod.rs")), "2024");
        assert_eq!(e.of(Path::new("app/examples/demo.rs")), "2021");
        assert_eq!(e.of(Path::new("app/build.rs")), "2024");
        assert_eq!(e.of(Path::new("loose.rs")), "2015");
    }
}
