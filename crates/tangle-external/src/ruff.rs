//! Ruff at tangle's pinned version, under the config tangle writes: every stable rule
//! (`select = ["ALL"]` without preview) at Ruff's default thresholds, less [`EXCLUDED`], or the ones
//! a cited `only` names ([`crate::selection`]).
//!
//! ```toml
//! [external.ruff]
//! format = { line-length = 100, quote-style = "single" }
//! [external.ruff.rule-options.isort]
//! known-first-party = ["pipeline"]
//! ```

use crate::catalog;
use crate::owned::{self, Exempted, Form, GENERATED};
use crate::ruff_rules::EXCLUDED;
use crate::selection::Selection;
use crate::tools::{Ctx, Job, outside_job, parse_ruff, parse_ruff_format, routed};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

/// `[external.ruff.format]` keys: Ruff's own top-level settings for the first two, `[format]`
/// settings for the rest.
const FORMAT_TOP: &[&str] = &["line-length", "indent-width"];
pub(crate) const FORMAT_KEYS: &[&str] = &[
    "line-length",
    "indent-width",
    "quote-style",
    "indent-style",
    "line-ending",
    "skip-magic-trailing-comma",
    "docstring-code-format",
];

/// `[external.ruff.rule-options.<plugin>]` keys tangle accepts: each names repository entities
/// or can only add findings. Thresholds (`max-args`, `max-complexity`), ignore lists and
/// pydocstyle's `convention` (which turns rules off) are not on it.
pub(crate) const RULE_OPTIONS: &[(&str, &[&str])] = &[
    (
        "isort",
        &[
            "known-first-party",
            "known-third-party",
            "known-local-folder",
            "extra-standard-library",
        ],
    ),
    ("flake8-tidy-imports", &["banned-api", "banned-module-level-imports"]),
    (
        "flake8-import-conventions",
        &["extend-aliases", "banned-aliases", "banned-from"],
    ),
    ("flake8-bugbear", &["extend-immutable-calls"]),
    (
        "flake8-type-checking",
        &["runtime-evaluated-base-classes", "runtime-evaluated-decorators"],
    ),
    ("pep8-naming", &["classmethod-decorators", "staticmethod-decorators"]),
    ("pydocstyle", &["property-decorators"]),
];

const REMOVED: &[(&str, &str)] = &[
    ("roots", "Ruff lints every Python file in the workspace"),
    ("warnings", "every rule tangle enables is an error"),
];

pub fn scope(table: &toml::Table) -> Result<Vec<String>> {
    read(table)?;
    Ok(crate::tools::here())
}

struct Section {
    only: Option<Selection>,
    format: toml::Table,
    rule_options: toml::Table,
}

fn read(table: &toml::Table) -> Result<Section> {
    owned::reject_removed("ruff", table, REMOVED)?;
    for key in table.keys() {
        // `reason` cites the record for `only`; `detect::resolve` judges it.
        if !["format", "only", "reason", "rule-options"].contains(&key.as_str()) {
            bail!("[external.ruff] unknown key `{key}` (known: format, only, reason, rule-options)");
        }
    }
    if table.get("format").is_some_and(toml::Value::is_bool) {
        bail!(
            "[external.ruff] `format = true` was removed in tangle 1.0: `ruff format --check` always runs, and `format` now holds formatter style (README, \"Upgrading to 1.0\")"
        );
    }
    let table_at = |k: &str| -> Result<toml::Table> {
        match table.get(k) {
            None => Ok(toml::Table::new()),
            Some(toml::Value::Table(t)) => Ok(t.clone()),
            Some(_) => bail!("[external.ruff] `{k}` must be a table"),
        }
    };
    let format = table_at("format")?;
    owned::allowed("ruff", "format", &format, FORMAT_KEYS, "formatter style only")?;
    let rule_options = table_at("rule-options")?;
    for (plugin, value) in &rule_options {
        let Some(toml::Value::Table(t)) = Some(value) else {
            bail!("[external.ruff.rule-options] `{plugin}` must be a table");
        };
        let keys = RULE_OPTIONS
            .iter()
            .find(|(p, _)| p == plugin)
            .map(|(_, k)| *k)
            .unwrap_or(&[]);
        owned::allowed(
            "ruff",
            &format!("rule-options.{plugin}"),
            t,
            keys,
            "thresholds and ignore lists stay at Ruff's defaults; live with a finding through [[exemptions]] or the baseline",
        )?;
    }
    Ok(Section {
        only: Selection::read(table)?,
        format,
        rule_options,
    })
}

/// The Ruff config for `root`: `form` decides paths' base and whether exemptions are compiled.
pub fn config(
    root: &Path,
    files: &[PathBuf],
    table: &toml::Table,
    exclude: &[String],
    exempted: &[Exempted],
    form: Form,
) -> Result<String> {
    let o = read(table)?;
    let mut doc = toml::Table::new();
    let projects = python_projects(files);
    let floor = projects
        .iter()
        .filter_map(|d| owned::requires_python(&root.join(d)))
        .min();
    if let Some((major, minor)) = floor {
        doc.insert("target-version".into(), format!("py{major}{minor}").into());
    }
    doc.insert("src".into(), src(root, &projects, form));
    for key in FORMAT_TOP {
        if let Some(v) = o.format.get(*key) {
            doc.insert((*key).into(), v.clone());
        }
    }
    if !exclude.is_empty() {
        let globs = exclude
            .iter()
            .filter_map(|g| owned::segment_globs(g, true))
            .flatten()
            .map(|g| owned::anchored(&g));
        doc.insert(
            "extend-exclude".into(),
            strings(globs.collect::<Vec<_>>().iter().map(String::as_str)),
        );
    }
    doc.insert("lint".into(), lint(&o, exempted, form).into());
    let format = format(&o, exempted, form);
    if !format.is_empty() {
        doc.insert("format".into(), format.into());
    }
    let text = toml::to_string(&doc)?;
    Ok(match form {
        Form::Sync => format!("# {GENERATED}\n{text}"),
        Form::Run => text,
    })
}

/// Each directory holding a `pyproject.toml`, root-relative (`""` for the root).
pub(crate) fn python_projects(files: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "pyproject.toml"))
        .map(|f| crate::tools::slash(f.parent().unwrap_or(Path::new(""))))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Where first-party packages live, for isort: the root and each Python project, each with its
/// `src/` layout. Absolute in a run config, which lives outside the repository.
fn src(root: &Path, projects: &[String], form: Form) -> toml::Value {
    let mut dirs: Vec<String> = vec![String::new()];
    dirs.extend(projects.iter().filter(|d| !d.is_empty()).cloned());
    let mut out = Vec::new();
    for d in dirs {
        for sub in [d.clone(), if d.is_empty() { "src".into() } else { format!("{d}/src") }] {
            out.push(match (form, sub.as_str()) {
                (Form::Run, _) => crate::tools::slash(&root.join(&sub)),
                (Form::Sync, "") => ".".into(),
                (Form::Sync, _) => sub,
            });
        }
    }
    toml::Value::Array(out.into_iter().map(toml::Value::from).collect())
}

fn strings<'a>(items: impl IntoIterator<Item = &'a str>) -> toml::Value {
    toml::Value::Array(items.into_iter().map(toml::Value::from).collect())
}

/// `[lint]`: every stable rule, or those `only` names, less the exclusions, the repository's rule options, and in the
/// synced config each valid exemption as a per-file ignore.
fn lint(o: &Section, exempted: &[Exempted], form: Form) -> toml::Table {
    let mut lint = toml::Table::new();
    lint.extend(selected(o.only.as_ref()));
    lint.insert("preview".into(), false.into());
    lint.insert("ignore".into(), strings(EXCLUDED.iter().map(|(c, _, _)| *c)));
    // flake8-quotes agrees with the formatter's quote style, or Q000 fights `ruff format`.
    let quotes = match o.format.get("quote-style").and_then(|q| q.as_str()) {
        Some("single") => "single",
        _ => "double",
    };
    let mut flake8_quotes = toml::Table::new();
    flake8_quotes.insert("inline-quotes".into(), quotes.into());
    lint.insert("flake8-quotes".into(), flake8_quotes.into());
    for (plugin, value) in &o.rule_options {
        lint.insert(plugin.clone(), value.clone());
    }
    if form == Form::Sync {
        let mut per_file = toml::Table::new();
        for e in exempted.iter().filter(|e| e.code != "format" && e.code != SYNTAX) {
            for g in owned::segment_globs(&e.glob, true)
                .unwrap_or_default()
                .iter()
                .map(|g| owned::anchored(g))
            {
                if let toml::Value::Array(codes) = per_file.entry(g).or_insert_with(|| toml::Value::Array(Vec::new())) {
                    codes.push(e.code.clone().into());
                }
            }
        }
        if !per_file.is_empty() {
            lint.insert("per-file-ignores".into(), per_file.into());
        }
    }
    lint
}

/// `[lint] select`, and `external` when `only` leaves out rules a `noqa` may name.
fn selected(only: Option<&Selection>) -> toml::Table {
    let list = |items: &[String]| strings(items.iter().map(String::as_str));
    let mut out = toml::Table::new();
    out.insert(
        "select".into(),
        only.map_or_else(|| strings(["ALL"]), |o| list(o.entries())),
    );
    let external = only.map(Selection::external).unwrap_or_default();
    if !external.is_empty() {
        out.insert("external".into(), list(&external));
    }
    out
}

/// `[format]`: the repository's style, and in the synced config the files exempted from
/// formatting.
fn format(o: &Section, exempted: &[Exempted], form: Form) -> toml::Table {
    let mut format: toml::Table = o
        .format
        .iter()
        .filter(|(k, _)| !FORMAT_TOP.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if form == Form::Sync {
        let excluded: Vec<String> = exempted
            .iter()
            .filter(|e| e.code == "format")
            .filter_map(|e| owned::segment_globs(&e.glob, true))
            .flatten()
            .map(|g| owned::anchored(&g))
            .collect();
        if !excluded.is_empty() {
            format.insert("exclude".into(), strings(excluded.iter().map(String::as_str)));
        }
    }
    format
}

/// Exemptions the synced config cannot carry.
/// The code tangle gives a file Ruff cannot parse: no Ruff selector names it.
const SYNTAX: &str = "syntax";

pub fn inexpressible(exempted: &[Exempted]) -> Vec<&Exempted> {
    exempted
        .iter()
        .filter(|e| e.code == SYNTAX || owned::segment_globs(&e.glob, true).is_none())
        .collect()
}

pub fn plan(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let python = |rel: &Path| matches!(rel.extension().and_then(|e| e.to_str()), Some("py" | "pyi"));
    let files = routed(ctx, python);
    if files.is_empty() {
        return Err(crate::tools::nothing_to_lint("ruff", "Python file"));
    }
    let text = config(ctx.root, ctx.files, table, ctx.exclude, &[], Form::Run)?;
    let file = owned::run_config("ruff.toml", &text)?;
    let program = catalog::ready("ruff")?.program;
    let mut jobs = Vec::new();
    for chunk in owned::chunks(&files, 2000) {
        let mut check = vec![
            "check".to_string(),
            "--config".into(),
            file.to_string_lossy().into_owned(),
            "--output-format".into(),
            "json".into(),
            "--no-fix".into(),
            "--".into(),
        ];
        check.extend(chunk.iter().cloned());
        let mut format = vec![
            "format".to_string(),
            "--check".into(),
            "--config".into(),
            file.to_string_lossy().into_owned(),
            "--".into(),
        ];
        format.extend(chunk.iter().cloned());
        let label = format!("ruff check ({} files)", chunk.len());
        jobs.push(threads(outside_job(
            "ruff",
            label,
            ctx,
            program.clone(),
            check,
            10,
            std::sync::Arc::new(parse_ruff),
        )));
        let label = format!("ruff format ({} files)", chunk.len());
        jobs.push(threads(outside_job(
            "ruff",
            label,
            ctx,
            program.clone(),
            format,
            5,
            std::sync::Arc::new(parse_ruff_format),
        )));
    }
    Ok(jobs)
}

/// One core's worth of work inside tangle's pool (see the oversubscription constraint).
fn threads(mut job: Job) -> Job {
    job.env.push(("RAYON_NUM_THREADS".into(), "1".into()));
    job.warnings = false;
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(s: &str) -> toml::Table {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn selects_everything_stable_and_compiles_exemptions_only_when_synced() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let t = table(
            "format = { line-length = 100, quote-style = \"single\" }\n[rule-options.isort]\nknown-first-party = [\"app\"]\n",
        );
        let ex = [Exempted {
            code: "T201".into(),
            glob: "scripts/*.py".into(),
        }];
        let run = config(dir, &[], &t, &["fixtures/**".into()], &ex, Form::Run).unwrap();
        assert!(
            run.contains("select = [\"ALL\"]") && run.contains("preview = false"),
            "{run}"
        );
        // Every stable rule except the exclusions, each of a known kind.
        let doc: toml::Table = toml::from_str(&run).unwrap();
        let ignore: Vec<&str> = doc["lint"]["ignore"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(ignore, EXCLUDED.iter().map(|(c, _, _)| *c).collect::<Vec<_>>());
        assert!(EXCLUDED.iter().all(|(_, k, _)| owned::EXCLUSION_KINDS.contains(k)));
        assert!(
            run.contains("line-length = 100") && run.contains("quote-style = \"single\""),
            "{run}"
        );
        assert!(run.contains("inline-quotes = \"single\""), "{run}");
        assert!(run.contains("known-first-party = [\"app\"]"), "{run}");
        assert!(run.contains("extend-exclude = [\"fixtures/**\"]"), "{run}");
        assert!(!run.contains("per-file-ignores") && !run.contains(GENERATED), "{run}");
        let sync = config(dir, &[], &t, &["fixtures/**".into()], &ex, Form::Sync).unwrap();
        assert!(sync.starts_with(&format!("# {GENERATED}")), "{sync}");
        assert!(sync.contains("\"scripts/*.py\" = [\"T201\"]"), "{sync}");
        assert!(sync.contains("\"scripts/*/**/*.py\" = [\"T201\"]"), "{sync}");
        // The written config parses as TOML.
        let _: toml::Table = toml::from_str(&sync).unwrap();
    }

    #[test]
    fn only_replaces_all_in_both_forms_and_keeps_the_exclusions() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for form in [Form::Run, Form::Sync] {
            let lint = |t: &str| {
                let text = config(dir, &[], &table(t), &[], &[], form).unwrap();
                toml::from_str::<toml::Table>(&text).unwrap()["lint"]
                    .as_table()
                    .unwrap()
                    .clone()
            };
            let some = lint("only = [\"F\", \"D\"]\nreason = \"x\"");
            assert_eq!(some["select"], strings(["F", "D"]));
            assert_eq!(some["ignore"], lint("")["ignore"]);
            assert!(!some.contains_key("external"));
            assert!(lint("only = [\"RUF\"]").contains_key("external"));
        }
        assert!(read(&table("only = [\"ZZZ\"]")).is_err());
    }

    #[test]
    fn nested_projects_set_the_version_floor_and_first_party_roots() {
        let dir = std::env::temp_dir().join(format!("tangle-ruff-projects-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("packages/pipeline")).unwrap();
        std::fs::write(
            dir.join("packages/pipeline/pyproject.toml"),
            "[project]\nname = \"p\"\nrequires-python = \">=3.12\"\n",
        )
        .unwrap();
        let files = [PathBuf::from("packages/pipeline/pyproject.toml")];
        let sync = config(&dir, &files, &table(""), &[], &[], Form::Sync).unwrap();
        let doc: toml::Table = toml::from_str(sync.split_once('\n').unwrap().1).unwrap();
        assert_eq!(doc["target-version"].as_str(), Some("py312"), "{sync}");
        let src: Vec<&str> = doc["src"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(src, [".", "src", "packages/pipeline", "packages/pipeline/src"]);
        let run = config(&dir, &files, &table(""), &[], &[], Form::Run).unwrap();
        assert!(
            run.contains(&crate::tools::slash(&dir.join("packages/pipeline/src"))),
            "{run}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_syntax_exemption_is_inexpressible() {
        let ex = [
            Exempted {
                code: "syntax".into(),
                glob: "gen/**".into(),
            },
            Exempted {
                code: "T201".into(),
                glob: "gen/**".into(),
            },
        ];
        assert_eq!(
            inexpressible(&ex).iter().map(|e| e.code.as_str()).collect::<Vec<_>>(),
            ["syntax"]
        );
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sync = config(dir, &[], &table(""), &[], &ex, Form::Sync).unwrap();
        assert!(!sync.contains("\"syntax\""), "{sync}");
    }

    #[test]
    fn slash_less_globs_are_anchored_at_the_root() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let ex = [Exempted {
            code: "E402".into(),
            glob: "conftest.py".into(),
        }];
        let sync = config(dir, &[], &table(""), &["*.tmp.py".into()], &ex, Form::Sync).unwrap();
        let doc: toml::Table = toml::from_str(sync.split_once('\n').unwrap().1).unwrap();
        // Ruff matches a slash-less pattern against every basename; tangle's is the root's file.
        assert!(doc["lint"]["per-file-ignores"].get("./conftest.py").is_some(), "{sync}");
        let excluded: Vec<&str> = doc["extend-exclude"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        // tangle's `*` crosses `/`: the root's files and every one below.
        assert_eq!(excluded, ["./*.tmp.py", "*/**/*.tmp.py"]);
    }

    #[test]
    fn thresholds_levels_and_removed_keys_are_errors() {
        let e = read(&table("[rule-options.pylint]\nmax-args = 1000\n")).err().unwrap();
        assert!(e.to_string().contains("max-args"), "{e}");
        assert!(read(&table("[rule-options.pydocstyle]\nconvention = \"google\"\n")).is_err());
        assert!(
            read(&table("warnings = true"))
                .err()
                .unwrap()
                .to_string()
                .contains("Upgrading to 1.0")
        );
        assert!(read(&table("roots = [\".\"]")).is_err());
        assert!(
            read(&table("format = true"))
                .err()
                .unwrap()
                .to_string()
                .contains("always runs")
        );
        assert!(read(&table("format = { select = [\"E\"] }")).is_err());
    }
}
