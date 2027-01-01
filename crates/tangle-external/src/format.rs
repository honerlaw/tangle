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
use crate::paths::project_path;
use crate::tools::Output;
use crate::{biome, catalog, detect, install, ruff, rust};
use anyhow::{Context, Result, anyhow, bail};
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
/// When a tool's section is malformed, before anything is written. A tool that cannot be fetched
/// or located, or that runs and fails, is an [`Outcome::failures`] entry instead, and the other
/// tools still run.
pub fn run(req: &Request<'_>) -> Result<Outcome> {
    let config = detect::resolve(req.config, req.root, req.files)?.config;
    let tables = |tool: &str| config.external.get(tool);
    // Every section is read before any file is written.
    let biome_table = tables("biome").map(|t| biome::scope(t).map(|_| t)).transpose()?;
    let ruff_table = tables("ruff").map(|t| ruff::scope(t).map(|_| t)).transpose()?;
    let rustfmt = tables("rustfmt")
        .map(|t| rust::rustfmt_scope(t).map(|scope| (t, scope)))
        .transpose()?;
    let mut out = Outcome::default();
    if let Some(table) = biome_table {
        let files = pick(req, "biome/format", is_biome);
        if !files.is_empty() {
            let r = format_biome(req, &config, table, &files, &mut out);
            record(&mut out, "biome", r);
        }
    }
    if let Some(table) = ruff_table {
        let files = pick(req, "ruff/format", is_python);
        if !files.is_empty() {
            let r = format_ruff(req, &config, table, &files, &mut out);
            record(&mut out, "ruff", r);
        }
    }
    // The packages each rustfmt root holds, once read: a named file under none is left alone.
    let mut packages: Option<Vec<PathBuf>> = None;
    if let Some((table, scope)) = rustfmt
        && !pick(req, "rustfmt/format", is_rust).is_empty()
    {
        match rust::rustfmt_config(table, Form::Run).and_then(|t| owned::run_config("rustfmt.toml", &t)) {
            Ok(file) => {
                for r in &scope {
                    let result = rustfmt_root(req, r, &file, &mut out).map(|held| {
                        packages.get_or_insert_with(Vec::new).extend(held);
                    });
                    record(&mut out, "rustfmt", result);
                }
            }
            Err(e) => record(&mut out, "rustfmt", Err(e)),
        }
    }
    out.left_alone = named_but_left_alone(req, &config, packages.as_deref());
    Ok(out)
}

/// A tool's error, as a failure of the run rather than its end.
fn record(out: &mut Outcome, tool: &str, result: Result<()>) {
    if let Err(e) = result {
        out.failures.push(format!("{tool}: {e:#}"));
    }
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
    let dictated = biome::anchored(req.root, biome::dictated(req.root, req.files));
    let text = biome::config(table, &deps, tsc, &dictated, &config.exclude, &[], Form::Run)?;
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

/// Each named file `tangle format` leaves alone, with why. `packages` holds the Cargo package
/// directories under the rustfmt roots, when they were read.
fn named_but_left_alone(req: &Request<'_>, config: &Config, packages: Option<&[PathBuf]>) -> Vec<(PathBuf, String)> {
    req.selection
        .unwrap_or_default()
        .iter()
        .filter(|p| req.root.join(p).is_file())
        .filter_map(|p| left_alone(req, config, packages, p).map(|why| (p.clone(), why)))
        .collect()
}

/// Why a named file is not one `tangle format` formats, or `None` when it is.
fn left_alone(req: &Request<'_>, config: &Config, packages: Option<&[PathBuf]>, rel: &Path) -> Option<String> {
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
    if req.exemptions.covers(&rule, rel) {
        return Some(format!("a cited exemption of `{rule}` covers it"));
    }
    (tool == "rustfmt" && packages.is_some_and(|held| !held.iter().any(|d| rel.starts_with(d))))
        .then(|| "no Cargo package under a rustfmt root holds it, so `cargo fmt` never reaches it".into())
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
    let names: Vec<String> = files.iter().map(|f| crate::paths::slash(f)).collect();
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
/// Returns the package directories the root holds.
fn rustfmt_root(req: &Request<'_>, rel_root: &str, config_file: &Path, out: &mut Outcome) -> Result<Vec<PathBuf>> {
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
    // A file rustfmt cannot parse prints an error and no diff; with another file's diff beside
    // it, the exit code alone does not show it.
    if stderr.lines().any(|l| l.starts_with("error")) {
        out.failures.push(format!(
            "rustfmt: cargo fmt --check in {rel_root}: {}",
            crate::tools::tail(&stderr, "")
        ));
    }
    let editions = Editions::read(&cwd, req.root)?;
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
    for f in files {
        let Some(edition) = editions.of(&f) else {
            out.failures
                .push(format!("rustfmt {}: no Cargo package holds it", f.display()));
            continue;
        };
        match rustfmt_file(&req.root.join(&f), &cwd, edition, &config_path) {
            Ok(true) => out.formatted.push(("rustfmt", f)),
            Ok(false) => {}
            Err(e) => out.failures.push(format!("rustfmt {}: {e:#}", f.display())),
        }
    }
    Ok(editions.packages.into_iter().map(|p| p.dir).collect())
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

/// One Cargo package: its directory and edition, and each target's source directory and edition,
/// as cargo resolves them (`edition.workspace = true`, virtual workspaces, a target's own
/// `edition`). Directories are project-relative.
struct Package {
    dir: PathBuf,
    edition: String,
    targets: Vec<(PathBuf, String)>,
}

struct Editions {
    packages: Vec<Package>,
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
        Ok(Self::from_metadata(&meta, cwd, root))
    }

    fn from_metadata(meta: &serde_json::Value, cwd: &Path, root: &Path) -> Self {
        let dir_of = |file: &str| -> PathBuf {
            project_path(file, cwd, root)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        };
        let packages = meta["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                Some(Package {
                    dir: dir_of(p["manifest_path"].as_str()?),
                    edition: p["edition"].as_str()?.to_string(),
                    targets: p["targets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|t| Some((dir_of(t["src_path"].as_str()?), t["edition"].as_str()?.to_string())))
                        .collect(),
                })
            })
            .collect();
        Self { packages }
    }

    /// The edition cargo gives `rel`: of the package whose directory is its deepest ancestor, the
    /// target whose source directory is the deepest ancestor, else the package's own. `None` when
    /// no package holds it.
    fn of(&self, rel: &Path) -> Option<&str> {
        let package = self
            .packages
            .iter()
            .filter(|p| rel.starts_with(&p.dir))
            .max_by_key(|p| p.dir.components().count())?;
        let target = package
            .targets
            .iter()
            .filter(|(d, _)| rel.starts_with(d) && d.starts_with(&package.dir))
            .max_by_key(|(d, _)| d.components().count());
        Some(target.map_or(package.edition.as_str(), |(_, e)| e.as_str()))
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
    fn a_file_takes_its_own_packages_target_edition() {
        let root = Path::new("/r");
        let meta = serde_json::json!({ "packages": [
            { "manifest_path": "/r/Cargo.toml", "edition": "2021",
              "targets": [{ "src_path": "/r/build.rs", "edition": "2021" }, { "src_path": "/r/src/main.rs", "edition": "2021" }] },
            { "manifest_path": "/r/crates/foo/Cargo.toml", "edition": "2024",
              "targets": [{ "src_path": "/r/crates/foo/src/lib.rs", "edition": "2024" },
                          { "src_path": "/r/crates/foo/examples/demo.rs", "edition": "2018" }] },
        ]});
        let e = Editions::from_metadata(&meta, root, root);
        assert_eq!(e.of(Path::new("src/deep/mod.rs")), Some("2021"));
        // A shallower target of another package (the root's build.rs) does not win.
        assert_eq!(e.of(Path::new("crates/foo/gen/out.rs")), Some("2024"));
        assert_eq!(e.of(Path::new("crates/foo/src/a/b.rs")), Some("2024"));
        assert_eq!(e.of(Path::new("crates/foo/examples/demo.rs")), Some("2018"));
        let loose = Editions::from_metadata(&serde_json::json!({ "packages": [] }), root, root);
        assert_eq!(loose.of(Path::new("scripts/gen.rs")), None);
    }
}
