//! Planning oxlint's runs: which files, under which config, with which tsconfigs.

use super::config;
use super::project::{self, Project};
use super::report;
use super::walk::{Found, Listed};
use crate::catalog::{self, Unavailable};
use crate::owned::{self, Form};
use crate::paths::slash;
use crate::tools::{Ctx, Job, Output, nothing_to_lint, outside_job};
use anyhow::{Context as _, Result};
use rayon::prelude::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Bytes of file names per command line: under every platform's limit, which also counts the
/// environment. A run is split only past it, since each process loads its projects again.
const COMMAND_LINE: usize = 512 * 1024;

/// What oxlint runs as tsgolint: the request oxlint writes to its standard input, with its empty
/// `source_overrides` replaced by the tsconfigs in `$TANGLE_TSCONFIGS`. Were a later oxlint to send
/// a map of its own, tsgolint would refuse the second key, which ends the run.
pub(super) const SHIM: &str = r#"#!/bin/sh
# Written by tangle: gives tsgolint the strict flags tangle passes tsc.
{
  printf '{"source_overrides":'
  cat "$TANGLE_TSCONFIGS"
  printf ','
  tail -c +2 | LC_ALL=C sed 's/"source_overrides":null,//'
} | "$TANGLE_TSGOLINT" "$@"
"#;

/// Whether oxlint skips `file` however it is named: it takes the name for a minified bundle.
fn minified(file: &Path) -> bool {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    [".min.", "-min.", "_min."].iter().any(|m| name.contains(m))
}

/// `files` in order, split where a command line would grow past `limit` bytes.
fn command_lines(files: Vec<String>, limit: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut size = 0;
    for f in files {
        if out.is_empty() || size + f.len() > limit {
            out.push(Vec::new());
            size = 0;
        }
        size += f.len() + 1;
        out.last_mut().expect("just pushed").push(f);
    }
    out
}

/// The shim, in the cache with the binaries: a temporary directory may not allow running one.
fn shim() -> Result<PathBuf> {
    let file = catalog::cache_root()?
        .join("configs")
        .join(catalog::sha256_hex(SHIM.as_bytes()))
        .join("tsgolint.sh");
    if std::fs::read_to_string(&file).is_ok_and(|t| t == SHIM) {
        return Ok(file);
    }
    std::fs::create_dir_all(file.parent().expect("a file has a parent"))
        .with_context(|| format!("cannot create {}", file.display()))?;
    catalog::install_binary(SHIM.as_bytes(), &file)?;
    Ok(file)
}

/// What tsgolint reads in place of each project's tsconfig, and of each one those reference.
fn overrides(listed: &Listed<'_>) -> Map<String, Value> {
    let strict = listed.projects.values().flatten().map(|p| p.strict.clone());
    let referenced: BTreeSet<String> = listed
        .projects
        .keys()
        .flat_map(|p| Found::read(listed.root, p).closure)
        .filter(|p| !matches!(listed.projects.get(p), Some(Some(_))))
        .collect();
    referenced
        .iter()
        .filter_map(|p| project::referenced(listed.root, p))
        .chain(strict)
        .flat_map(|(names, text)| names.map(|name| (name, json!(text))))
        .collect()
}

/// One run, or more where the file names outgrow a command line.
///
/// # Errors
///
/// When a configured project cannot be read, or oxlint or tsgolint is not available.
pub fn plan(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let root = ctx.root;
    let read: Vec<(String, Result<Project>)> = config::projects(table)?
        .into_par_iter()
        .map(|p| {
            let project = project::read(root, &p);
            (p, project)
        })
        .collect();
    let mut listed = Listed {
        root,
        projects: BTreeMap::new(),
        found: HashMap::new(),
    };
    for (name, project) in read {
        let project = match project {
            Ok(p) => Some(p),
            Err(e) if e.is::<Unavailable>() => return Err(e),
            Err(e) => {
                ctx.unreadable(e.context(name.clone()))?;
                None
            }
        };
        listed.projects.insert(name, project);
    }
    let mut handed: Vec<(String, String)> = ctx
        .files
        .iter()
        .filter(|f| {
            f.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| crate::biome::EXTENSIONS.contains(&e))
                && !minified(f)
        })
        .filter_map(|f| Some((listed.takes(f)?, slash(f))))
        .collect();
    // One project's files stay together, so a split loads as few projects twice as it can.
    handed.sort();
    if handed.is_empty() {
        return if ctx.detected {
            Ok(Vec::new())
        } else {
            Err(nothing_to_lint("oxlint", "file in the projects it lists"))
        };
    }
    let first = handed[0].0.clone();
    let overrides = overrides(&listed);
    let tsconfigs = ctx.scratch.join("oxlint-tsconfigs.json");
    crate::tools::write(&tsconfigs, &Value::Object(overrides).to_string())?;
    let settings = owned::run_config("oxlintrc.json", &config::config(&[], &[], Form::Run)?)?;
    let program = catalog::ready("oxlint")?.program;
    let env = [
        ("OXLINT_TSGOLINT_PATH", shim()?),
        ("TANGLE_TSGOLINT", catalog::ready("tsgolint")?.program),
        ("TANGLE_TSCONFIGS", tsconfigs),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()));
    let files = handed.into_iter().map(|(_, f)| f).collect();
    Ok(command_lines(files, COMMAND_LINE)
        .into_iter()
        .map(|files| {
            let mut args = vec![
                "--config".to_string(),
                settings.to_string_lossy().into_owned(),
                "--disable-nested-config".into(),
                "--no-ignore".into(),
                "--format=json".into(),
                "--".into(),
            ];
            let count = files.len();
            args.extend(files);
            let project = first.clone();
            let mut job = outside_job(
                "oxlint",
                format!("oxlint ({count} files)"),
                ctx,
                program.clone(),
                args,
                90,
                std::sync::Arc::new(move |out: &Output<'_>| report::parse(out, count, &project)),
            );
            job.env.extend(env.clone());
            job
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn names_oxlint_takes_for_bundles_are_left_out() {
        for f in ["a.min.js", "lib/a-min.js", "a_min.ts", "a.min.d.ts", "a-min.test.ts"] {
            assert!(minified(Path::new(f)), "{f}");
        }
        for f in ["a.ts", "admin.ts", "min.ts", "x-min-y.ts", "a.MIN.ts", "b.min.d/a.ts"] {
            assert!(!minified(Path::new(f)), "{f}");
        }
    }

    #[test]
    fn a_command_line_is_split_only_past_the_limit() {
        let files = names(&["aaaa", "bbbb", "cccc"]);
        let whole = command_lines(files.clone(), 100);
        assert_eq!(whole, std::slice::from_ref(&files));
        assert_eq!(command_lines(files, 10), [names(&["aaaa", "bbbb"]), names(&["cccc"])]);
        assert_eq!(command_lines(Vec::new(), 10), Vec::<Vec<String>>::new());
    }
}
