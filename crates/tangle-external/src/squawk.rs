//! squawk: Postgres migrations checked for statements that lock, rewrite or break a live
//! database (`adding-required-field`, `require-concurrent-index-creation`, …).
//!
//! Every rule runs, the opt-in ones included, from a config tangle writes (squawk otherwise
//! walks up from the working directory for a `.squawk.toml`). The options are facts about the
//! repository: which files are migrations, the Postgres version, and whether its migration
//! runner wraps each file in a transaction. That last one changes which findings fire and only
//! the repository knows it, so it has no default.

use crate::catalog;
use crate::paths::project_path;
use crate::tools::{
    Ctx, Job, Output, Raw, accept, here, json, nothing_to_lint, options, outside_job, raw, routed, tail, write,
};
use anyhow::{Context, Result, bail};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::sync::Arc;

/// squawk 2.75.0's rules that are off unless included (`Rule::is_opt_in`), less
/// `require-timeout-settings`, a deprecated alias of two rules that are on by default.
pub const OPT_IN_RULES: &[&str] = &[
    "require-table-schema",
    "ban-drop-trigger",
    "ban-alter-generated-expression",
    "ban-drop-index",
    "ban-set-default",
    "ban-disable-trigger",
    "ban-replica-identity",
    "ban-drop-policy",
    "ban-revoke",
    "ban-replace-view-function",
    "ban-alter-policy-condition",
    "ban-alter-policy-roles",
    "ban-create-policy",
    "ban-alter-function-options",
    "ban-alter-view-options",
    "ban-alter-role-options",
    "ban-alter-database-options",
    "ban-alter-row-level-security",
    "ban-new-write-restriction",
    "ban-add-enum-value",
    "ban-add-composite-attribute",
    "ban-add-column",
    "ban-detach-inheritance",
    "ban-alter-sequence-values",
    "ban-alter-system-options",
    "ban-alter-extension",
];

const DEFAULT_PATHS: &[&str] = &["**/migrations/**/*.sql"];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Options {
    /// The migration files, as globs over project-relative paths (`*` crosses `/`).
    #[serde(default)]
    paths: Vec<String>,
    /// The Postgres version the migrations run on (`"18"`, `"16.4"`).
    #[serde(default)]
    pg_version: Option<String>,
    /// Whether the migration runner wraps each file in a transaction. Required.
    assume_in_transaction: bool,
}

impl Options {
    fn read(table: &toml::Table) -> Result<Options> {
        let o: Options = options("squawk", table)?;
        if let Some(v) = &o.pg_version {
            let ok = v.split('.').count() <= 3
                && v.split('.')
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
            if !ok {
                bail!("[external.squawk] pg-version {v:?} is not a version like \"18\" or \"16.4\"");
            }
        }
        Ok(o)
    }

    fn paths(&self) -> Vec<String> {
        if self.paths.is_empty() {
            DEFAULT_PATHS.iter().map(|s| (*s).to_string()).collect()
        } else {
            self.paths.clone()
        }
    }
}

/// Validates the table when the config is read; squawk reads migrations anywhere in the tree.
pub fn scope(table: &toml::Table) -> Result<Vec<String>> {
    Options::read(table)?;
    Ok(here())
}

fn glob(p: &str) -> Result<GlobSet> {
    let p = p.strip_prefix("./").unwrap_or(p);
    let mut b = GlobSetBuilder::new();
    b.add(
        GlobBuilder::new(p)
            .build()
            .with_context(|| format!("[external.squawk] invalid glob {p:?}"))?,
    );
    Ok(b.build()?)
}

/// The config tangle hands squawk: every rule, the repository's two facts.
pub fn config(pg_version: Option<&str>, assume_in_transaction: bool) -> String {
    let mut out = String::from("excluded_rules = []\nincluded_rules = [\n");
    for r in OPT_IN_RULES {
        out.push_str(&format!("  \"{r}\",\n"));
    }
    out.push_str("]\n");
    out.push_str(&format!("assume_in_transaction = {assume_in_transaction}\n"));
    if let Some(v) = pg_version {
        out.push_str(&format!("pg_version = \"{v}\"\n"));
    }
    out
}

/// Whether `rel` is a file squawk lints when its section names no `paths`.
#[must_use]
pub fn is_migration(rel: &std::path::Path) -> bool {
    static DEFAULT: std::sync::LazyLock<Vec<GlobSet>> =
        std::sync::LazyLock::new(|| DEFAULT_PATHS.iter().map(|p| glob(p).expect("a valid glob")).collect());
    DEFAULT.iter().any(|g| g.is_match(rel))
}

pub fn plan(ctx: &Ctx<'_>, table: &toml::Table) -> Result<Vec<Job>> {
    let o = Options::read(table)?;
    let globs = o
        .paths()
        .iter()
        .map(|p| Ok((p.clone(), glob(p)?)))
        .collect::<Result<Vec<_>>>()?;
    let sql = |rel: &std::path::Path| rel.extension().and_then(|e| e.to_str()) == Some("sql");
    let files = routed(ctx, |rel| sql(rel) && globs.iter().any(|(_, g)| g.is_match(rel)));
    if files.is_empty() {
        return Err(nothing_to_lint("squawk", "migration matching its `paths`"));
    }
    // A moved migrations directory must not pass on what is left.
    for (raw_glob, g) in &globs {
        if !files.iter().any(|f| g.is_match(f)) {
            bail!("[external.squawk] paths entry {raw_glob:?} matches no SQL file");
        }
    }
    let program = catalog::ready("squawk")?.program;
    let config = write(
        &ctx.scratch.join("squawk.toml"),
        &config(o.pg_version.as_deref(), o.assume_in_transaction),
    )?;
    Ok(files
        .chunks(64)
        .enumerate()
        .map(|(i, batch)| {
            let mut args = vec![
                "--config".into(),
                config.clone(),
                "--reporter".into(),
                "json".into(),
                if o.assume_in_transaction {
                    "--assume-in-transaction".into()
                } else {
                    "--no-assume-in-transaction".into()
                },
            ];
            // A migration path starting with `-` must not read as a flag.
            args.push("--".into());
            args.extend(batch.iter().cloned());
            outside_job(
                "squawk",
                format!("squawk batch {}", i + 1),
                ctx,
                program.clone(),
                args,
                2,
                Arc::new(parse),
            )
        })
        .collect())
}

/// squawk prints a JSON array of violations, with 0-based lines and columns. It exits 1 both
/// for violations and for an error, which prints no JSON.
pub fn parse(out: &Output<'_>) -> Result<Vec<Raw>> {
    accept(out, &[0, 1], "squawk")?;
    if out.stdout.trim().is_empty() {
        if out.code == Some(0) {
            return Ok(Vec::new());
        }
        bail!("squawk aborted: {}", tail(out.stderr, out.stdout));
    }
    let json = json(out, "squawk")?;
    let Some(items) = json.as_array() else {
        bail!("squawk printed JSON that is not a list of violations");
    };
    Ok(items
        .iter()
        .map(|v| {
            let mut message = v["message"].as_str().unwrap_or_default().to_string();
            if let Some(help) = v["help"].as_str() {
                message.push_str(": ");
                message.push_str(help);
            }
            raw(
                v["rule_name"].as_str().unwrap_or("unknown"),
                message,
                project_path(v["file"].as_str().unwrap_or_default(), out.cwd, out.root),
                v["line"].as_u64().unwrap_or(0) + 1,
                v["column"].as_u64().unwrap_or(0) + 1,
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn out<'a>(code: i32, stdout: &'a str, root: &'a Path) -> Output<'a> {
        Output {
            code: Some(code),
            stdout,
            stderr: "boom",
            cwd: root,
            root,
        }
    }

    #[test]
    fn reads_violations_one_based() {
        // squawk 2.75.0's own JSON reporter snapshot (crates/squawk/src/reporter.rs).
        let stdout = r#"[{"file":"db/migrations/1.sql","line":1,"column":29,"level":"Warning","message":"adding a new column that is `not null` and has no default value to an existing table effectively makes it required","note":null,"help":"make the field nullable or add a non-volatile default","rule_name":"adding-required-field","column_end":62,"line_end":1}]"#;
        let root = Path::new("/repo");
        let got = parse(&out(1, stdout, root)).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].code, "adding-required-field");
        assert_eq!(got[0].file, Path::new("db/migrations/1.sql"));
        assert_eq!((got[0].line, got[0].column), (2, 30));
        assert!(
            got[0]
                .message
                .ends_with(": make the field nullable or add a non-volatile default")
        );
        assert!(parse(&out(0, "[]", root)).unwrap().is_empty());
        assert!(parse(&out(0, "", root)).unwrap().is_empty());
        // Exit 1 with no report is an error squawk hit, never a clean run.
        assert!(parse(&out(1, "", root)).is_err());
        assert!(parse(&out(2, "[]", root)).is_err());
    }

    #[test]
    fn options_are_repository_facts_and_the_transaction_one_is_required() {
        let t = |s: &str| -> toml::Table { toml::from_str(s).unwrap() };
        let missing = scope(&t("")).unwrap_err();
        assert!(format!("{missing:#}").contains("assume-in-transaction"), "{missing:#}");
        assert!(scope(&t("assume-in-transaction = true")).is_ok());
        assert!(
            scope(&t(
                "assume-in-transaction = false\npg-version = \"16.4\"\npaths = [\"db/*.sql\"]"
            ))
            .is_ok()
        );
        assert!(scope(&t("assume-in-transaction = true\npg-version = \"sixteen\"")).is_err());
        assert!(scope(&t("assume-in-transaction = true\nexcluded-rules = []")).is_err());
    }

    #[test]
    fn config_turns_every_rule_on() {
        let c = config(Some("18"), true);
        let parsed: toml::Table = toml::from_str(&c).unwrap();
        assert_eq!(parsed["excluded_rules"].as_array().unwrap().len(), 0);
        assert_eq!(parsed["included_rules"].as_array().unwrap().len(), OPT_IN_RULES.len());
        assert_eq!(parsed["assume_in_transaction"].as_bool(), Some(true));
        assert_eq!(parsed["pg_version"].as_str(), Some("18"));
        assert!(!config(None, false).contains("pg_version"));
    }
}
