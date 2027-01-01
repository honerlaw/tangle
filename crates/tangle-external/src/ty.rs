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
use crate::paths::slash;
use crate::tools::{Ctx, Job, dir, here, outside_job, parse_ty};
use anyhow::{Result, bail};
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
    let mut doc = toml::Table::new();
    if let Some((major, minor)) = owned::requires_python(&root.join(rel)) {
        let mut env = toml::Table::new();
        env.insert("python-version".into(), format!("{major}.{minor}").into());
        doc.insert("environment".into(), env.into());
    }
    let mut rules = toml::Table::new();
    rules.insert("all".into(), "error".into());
    doc.insert("rules".into(), rules.into());
    let prefix = rel.trim_start_matches("./").trim_end_matches('/');
    // tangle's excludes, re-based on the project. In a run they only save work: tangle drops
    // findings in excluded files anyway.
    let local = local_globs(
        prefix,
        exclude.iter().filter_map(|g| owned::segment_globs(g, true)).flatten(),
    );
    if !local.is_empty() {
        let mut src = toml::Table::new();
        src.insert("exclude".into(), strings(local));
        doc.insert("src".into(), src.into());
    }
    if form == Form::Sync {
        let overrides: Vec<toml::Value> = exempted
            .iter()
            .filter_map(|e| {
                let include = local_globs(prefix, owned::segment_globs(&e.glob, true)?);
                if include.is_empty() {
                    return None;
                }
                let mut rules = toml::Table::new();
                rules.insert(e.code.clone(), "ignore".into());
                let mut o = toml::Table::new();
                o.insert("include".into(), strings(include));
                o.insert("rules".into(), rules.into());
                Some(o.into())
            })
            .collect();
        if !overrides.is_empty() {
            doc.insert("overrides".into(), toml::Value::Array(overrides));
        }
    }
    let text = toml::to_string(&doc)?;
    Ok(match form {
        Form::Sync => format!("# {GENERATED}\n{text}"),
        Form::Run => text,
    })
}

fn strings(items: Vec<String>) -> toml::Value {
    toml::Value::Array(items.into_iter().map(toml::Value::from).collect())
}

/// Root-relative segment globs re-based on the project at `prefix`, anchored for ty's
/// gitignore-style matching; a glob that cannot match inside the project is dropped.
fn local_globs(prefix: &str, globs: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = globs
        .into_iter()
        .flat_map(|g| rebase(prefix, &g))
        .map(|g| owned::anchored(&g))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A root-relative segment glob re-based on the project at `prefix`, or `None` when no path
/// inside the project can match it. Each of the glob's leading segments is matched against the
/// prefix's: a wildcard segment that matches is consumed, as it can only match the prefix's
/// segment inside the project; `**` matches any depth, so what follows it applies inside too.
fn rebase(prefix: &str, glob: &str) -> Vec<String> {
    if prefix.is_empty() || prefix == "." {
        return vec![glob.to_string()];
    }
    let dirs: Vec<&str> = prefix.split('/').collect();
    let segments: Vec<&str> = glob.split('/').collect();
    let mut out = Vec::new();
    rebase_into(&dirs, &segments, &mut out);
    out.sort();
    out.dedup();
    out
}

/// Every remainder of `segments` once they have matched all of `dirs`: `**` matches no directory
/// or absorbs one and stays, so a glob after it can still match the project's own path.
fn rebase_into(dirs: &[&str], segments: &[&str], out: &mut Vec<String>) {
    let Some((dir, rest_dirs)) = dirs.split_first() else {
        if !segments.is_empty() {
            out.push(segments.join("/"));
        }
        return;
    };
    match segments.split_first() {
        None => {}
        Some((&"**", rest)) => {
            rebase_into(dirs, rest, out);
            rebase_into(rest_dirs, segments, out);
        }
        Some((seg, rest)) => {
            let matches = globset::GlobBuilder::new(seg)
                .literal_separator(true)
                .build()
                .is_ok_and(|g| g.compile_matcher().is_match(dir));
            if matches {
                rebase_into(rest_dirs, rest, out);
            }
        }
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
            // ty merges a user-level config from `$XDG_CONFIG_HOME/ty/`: point it at nothing.
            job.env.push((
                "XDG_CONFIG_HOME".into(),
                owned::empty_dir("no-user-config")?
                    .into_os_string()
                    .into_string()
                    .unwrap_or_default(),
            ));
            job.warnings = false;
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
        let doc: toml::Table = toml::from_str(&run).unwrap();
        assert_eq!(
            doc["src"]["exclude"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect::<Vec<_>>(),
            ["**/build/**", "fixtures/**"],
            "{run}"
        );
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
    fn globs_are_rebased_on_the_project_and_anchored() {
        // Leading segments must match the project's path; a wildcard that matches is consumed.
        assert_eq!(rebase("packages/pipeline", "packages/pipeline/gen/**"), ["gen/**"],);
        assert_eq!(rebase("packages/pipeline", "packages/*/gen/**"), ["gen/**"],);
        assert_eq!(rebase("packages/pipeline", "**/gen/**"), ["**/gen/**"],);
        assert_eq!(rebase("packages/pipeline", "*/*/x.py"), ["x.py"],);
        assert!(rebase("packages/pipeline", "apps/**").is_empty());
        assert!(rebase("packages/pipeline", "packages").is_empty());
        // After `**`, the rest can still match the project's own path, or one nested in it.
        assert_eq!(
            rebase("packages/pipeline", "**/pipeline/gen/*.py"),
            ["**/pipeline/gen/*.py", "gen/*.py"]
        );
        assert_eq!(rebase("packages/pipeline", "*/**/*/x.py"), ["**/*/x.py", "x.py"]);
        assert_eq!(rebase(".", "conftest.py"), ["conftest.py"],);
        // A slash-less glob is the project's own file, not one at any depth.
        let tangle_star = owned::segment_globs("packages/*.py", true).unwrap();
        // tangle's `*` crosses `/`: every .py at any depth under the project.
        assert_eq!(local_globs("packages/pipeline", tangle_star), ["**/*.py"]);
        assert_eq!(local_globs(".", ["conftest.py".to_string()]), ["./conftest.py"]);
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
