//! ty at tangle's pinned version, under the config tangle writes: every rule at error
//! (`[rules] all = "error"`, which also turns on the rules ty leaves off by default).
//!
//! ty resolves third-party imports from the project's environment: `VIRTUAL_ENV` when set,
//! otherwise the nearest `.venv` from the project up to the repository root (a uv workspace keeps
//! one at its root).
//!
//! ```toml
//! [external.ty]
//! roots = ["packages/pipeline"]   # its projects; default the repository root
//! ```

use crate::catalog;
use crate::owned::{self, Exempted, Form, GENERATED};
use crate::tools::{Ctx, Job, dir, here, outside_job, parse_ty, slash};
use anyhow::{Result, bail};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const REMOVED: &[(&str, &str)] = &[("warnings", "every rule tangle enables is an error")];

pub fn scope(table: &toml::Table) -> Result<Vec<String>> {
    roots(table)
}

pub fn roots(table: &toml::Table) -> Result<Vec<String>> {
    owned::reject_removed("ty", table, REMOVED)?;
    for key in table.keys() {
        if key != "roots" {
            bail!("[external.ty] unknown key `{key}` (known: roots)");
        }
    }
    match table.get("roots") {
        None => Ok(here()),
        Some(toml::Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| anyhow::anyhow!("[external.ty] `roots` must be a list of directories"))
            })
            .collect(),
        Some(_) => bail!("[external.ty] `roots` must be a list of directories"),
    }
}

/// The ty config for the project at `project` (project-relative to `root` as `rel`).
pub fn config(root: &Path, rel: &str, exclude: &[String], exempted: &[Exempted], form: Form) -> Result<String> {
    let mut out = String::new();
    if form == Form::Sync {
        writeln!(out, "# {GENERATED}")?;
    }
    let project = root.join(rel);
    if let Some((major, minor)) = owned::requires_python(&project) {
        writeln!(out, "[environment]\npython-version = \"{major}.{minor}\"\n")?;
    }
    writeln!(out, "[rules]\nall = \"error\"")?;
    // tangle's excludes, re-based on the project.
    let prefix = rel.trim_start_matches("./").trim_end_matches('/');
    let local: Vec<String> = exclude
        .iter()
        .map(|g| g.trim_start_matches("./"))
        .filter_map(|g| rebase(prefix, g))
        .collect();
    if !local.is_empty() {
        let globs: Vec<String> = local.iter().map(|g| format!("{g:?}")).collect();
        writeln!(out, "\n[src]\nexclude = [{}]", globs.join(", "))?;
    }
    if form == Form::Sync {
        for e in exempted {
            let Some(globs) = owned::segment_globs(&e.glob, true) else {
                continue;
            };
            let globs: Vec<String> = globs
                .iter()
                .filter_map(|g| rebase(prefix, g))
                .map(|g| format!("{g:?}"))
                .collect();
            if globs.is_empty() {
                continue;
            }
            writeln!(
                out,
                "\n[[overrides]]\ninclude = [{}]\n[overrides.rules]\n{} = \"ignore\"",
                globs.join(", "),
                e.code
            )?;
        }
    }
    Ok(out)
}

/// A root-relative glob re-based on the project at `prefix`, or `None` when it cannot match
/// inside it.
fn rebase(prefix: &str, glob: &str) -> Option<String> {
    if prefix.is_empty() || prefix == "." || glob.starts_with("**/") {
        Some(glob.to_string())
    } else {
        glob.strip_prefix(&format!("{prefix}/")).map(str::to_string)
    }
}

/// The environment ty reads, or an error when the project needs one and has none.
pub fn environment(root: &Path, project: &Path) -> Result<Option<PathBuf>> {
    if let Some(venv) = std::env::var_os("VIRTUAL_ENV").filter(|v| !v.is_empty()) {
        return Ok(Some(PathBuf::from(venv)));
    }
    let found = project
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .map(|d| d.join(".venv"))
        .find(|v| v.is_dir());
    if found.is_some() {
        return Ok(found);
    }
    if declares_dependencies(project) {
        let rel = slash(project.strip_prefix(root).unwrap_or(project));
        bail!(
            "ty needs the Python environment of {} (it declares dependencies, and there is no .venv at or above it and no VIRTUAL_ENV): run `uv sync` there",
            if rel.is_empty() { "." } else { &rel }
        );
    }
    Ok(None)
}

/// Whether `project` declares third-party dependencies ty must resolve.
fn declares_dependencies(project: &Path) -> bool {
    let requirements = std::fs::read_dir(project).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name();
        let n = n.to_string_lossy();
        n.starts_with("requirements") && n.ends_with(".txt")
    });
    if requirements {
        return true;
    }
    let Ok(text) = std::fs::read_to_string(project.join("pyproject.toml")) else {
        return false;
    };
    let Ok(doc) = toml::from_str::<toml::Table>(&text) else {
        return false;
    };
    let non_empty = |v: Option<&toml::Value>| match v {
        Some(toml::Value::Array(a)) => !a.is_empty(),
        Some(toml::Value::Table(t)) => t.values().any(|v| match v {
            toml::Value::Array(a) => !a.is_empty(),
            _ => true,
        }),
        _ => false,
    };
    let project_t = doc.get("project");
    non_empty(project_t.and_then(|p| p.get("dependencies")))
        || non_empty(project_t.and_then(|p| p.get("optional-dependencies")))
        || non_empty(doc.get("dependency-groups"))
        || doc
            .get("tool")
            .and_then(|t| t.get("poetry"))
            .and_then(|p| p.get("dependencies"))
            .and_then(|d| d.as_table())
            // Poetry lists `python` itself among its dependencies.
            .is_some_and(|d| d.keys().any(|k| k != "python"))
}

pub fn plan(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let program = catalog::ready("ty")?.program;
    roots(table)?
        .iter()
        .map(|r| {
            let project = dir(ctx.root, "ty", r)?;
            let has_python = ctx.files.iter().any(|f| {
                ctx.root.join(f).starts_with(&project)
                    && matches!(f.extension().and_then(|e| e.to_str()), Some("py" | "pyi"))
            });
            if !has_python {
                return Err(crate::tools::nothing_to_lint("ty", &format!("Python file under {r}")));
            }
            let text = config(ctx.root, r, ctx.exclude, &[], Form::Run)?;
            let file = owned::run_config("ty.toml", &text)?;
            let mut args = vec![
                "check".to_string(),
                "--config-file".into(),
                file.to_string_lossy().into_owned(),
                "--output-format".into(),
                "gitlab".into(),
                "--project".into(),
                project.to_string_lossy().into_owned(),
            ];
            if let Some(venv) = environment(ctx.root, &project)? {
                args.extend(["--python".into(), venv.to_string_lossy().into_owned()]);
            }
            let label = crate::tools::label("ty", ctx.root, &project);
            let mut job = outside_job(
                "ty",
                label,
                ctx,
                program.clone(),
                args,
                20,
                std::sync::Arc::new(parse_ty),
            );
            job.cwd = project;
            job.warnings = false;
            job.env.push(("TY_MAX_PARALLELISM".into(), "1".into()));
            Ok(job)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_at_error_and_overrides_only_when_synced() {
        let dir = std::env::temp_dir().join(format!("tangle-ty-config-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("svc")).unwrap();
        std::fs::write(
            dir.join("svc/pyproject.toml"),
            "[project]\nname = \"svc\"\nrequires-python = \">=3.12\"\n",
        )
        .unwrap();
        let ex = [Exempted {
            code: "unresolved-import".into(),
            glob: "svc/gen/**".into(),
        }];
        let run = config(
            &dir,
            "svc",
            &["svc/fixtures/**".into(), "**/build/**".into()],
            &ex,
            Form::Run,
        )
        .unwrap();
        assert!(
            run.contains("all = \"error\"") && run.contains("python-version = \"3.12\""),
            "{run}"
        );
        assert!(run.contains("exclude = [\"fixtures/**\", \"**/build/**\"]"), "{run}");
        assert!(!run.contains("overrides"), "{run}");
        let sync = config(&dir, "svc", &[], &ex, Form::Sync).unwrap();
        assert!(
            sync.contains("include = [\"gen/**\"]") && sync.contains("unresolved-import = \"ignore\""),
            "{sync}"
        );
        let _: toml::Table = toml::from_str(&sync).unwrap();
        assert!(roots(&toml::from_str("warnings = true").unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_with_dependencies_needs_an_environment() {
        let dir = std::env::temp_dir().join(format!("tangle-ty-env-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(
            dir.join("a/pyproject.toml"),
            "[project]\nname = \"a\"\ndependencies = [\"httpx\"]\n",
        )
        .unwrap();
        // SAFETY of the test: VIRTUAL_ENV is read, so the assertion only holds without it.
        if std::env::var_os("VIRTUAL_ENV").is_none() {
            let e = environment(&dir, &dir.join("a")).unwrap_err();
            assert!(e.to_string().contains("uv sync"), "{e}");
            std::fs::create_dir_all(dir.join(".venv")).unwrap();
            assert_eq!(environment(&dir, &dir.join("a")).unwrap(), Some(dir.join(".venv")));
        }
        std::fs::write(dir.join("a/pyproject.toml"), "[project]\nname = \"a\"\n").unwrap();
        assert!(!declares_dependencies(&dir.join("a")));
        std::fs::write(
            dir.join("a/pyproject.toml"),
            "[tool.poetry.dependencies]\npython = \"^3.12\"\n",
        )
        .unwrap();
        assert!(!declares_dependencies(&dir.join("a")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
