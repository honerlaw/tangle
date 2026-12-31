//! Language detection: the language linters a repository gets without naming them. Rust gets
//! clippy and rustfmt per Cargo workspace root; Python gets Ruff over every Python file and ty
//! per project; TypeScript and JavaScript get Biome over every such file and tsc per
//! `tsconfig.json`. An `[external.<tool>]` section supplies facts and may set the roots
//! detection would choose; `enabled = false` with a reason citing a record switches a tool off.
//!
//! The outside linters are detected too, each from the files it lints ([`OUTSIDE_DETECTED`]).
//! Detection only adds one: a section for a tool with nothing to lint stays an error. kubeconform
//! and squawk need a fact only the repository knows, so they are never detected; where they have
//! something to lint, [`Resolved::missing`] says so.
//!
//! `eslint`, whose rules are the repository's own, is detected from its flat configs where a
//! `package.json` declares it ([`eslint_configs`]); a section replaces that.

use crate::selection::Selection;
use crate::{directives, kustomize, outside, squawk};
use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tangle_core::Config;

/// The tools detection enables, in the order a report lists them.
pub const DETECTED: &[&str] = &["clippy", "rustfmt", "ruff", "ty", "biome", "tsc"];

/// The outside tools detection enables, in the order it looks for them: kustomize first, because
/// what lints the cluster depends on it.
pub const OUTSIDE_DETECTED: &[&str] = &[
    "kustomize",
    "kube-linter",
    "actionlint",
    "zizmor",
    "shellcheck",
    "hadolint",
    "tflint",
    "checkov",
    "osv-scanner",
    "trufflehog",
];

/// The tools a language gets, by file extension.
#[must_use]
pub fn language_tools(rel: &Path) -> Option<(&'static str, &'static [&'static str])> {
    match rel.extension().and_then(|e| e.to_str())? {
        "rs" => Some(("a Rust file", &["clippy", "rustfmt"])),
        "py" | "pyi" => Some(("a Python file", &["ruff", "ty"])),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => {
            Some(("a TypeScript or JavaScript file", &["biome", "tsc"]))
        }
        _ => None,
    }
}

/// A tool `[external.<tool>]` switches off with `enabled = false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disabled {
    pub tool: String,
    /// Why the reason does not qualify; `None` when it cites a record, so the tool is off.
    pub problem: Option<String>,
}

/// The config with detection applied: `[external]` holds every tool that runs, with detected
/// roots filled in, and none of the `enabled` / `reason` keys.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub config: Config,
    pub disabled: Vec<Disabled>,
    /// Why the reason for `[external.ruff] only` does not qualify, so every rule runs.
    pub uncited_only: Option<String>,
    /// The outside tools, and `eslint`, that run with no section of their own, each with the first file it was
    /// detected from.
    pub detected: BTreeMap<String, PathBuf>,
    /// The tools that have something to lint but need a fact from the repository first, each with
    /// the first file they would lint.
    pub missing: Vec<(&'static str, PathBuf)>,
}

impl Resolved {
    /// Whether a cited `enabled = false` switched `tool` off: its files count as covered.
    #[must_use]
    pub fn cited_off(&self, tool: &str) -> bool {
        self.disabled.iter().any(|d| d.tool == tool && d.problem.is_none())
    }
}

/// Apply detection over `files` (root-relative) to `config`.
///
/// # Errors
///
/// When an `[external.<tool>]` section's `enabled` or `reason` has the wrong type, a reason comes
/// without `enabled = false` or Ruff's `only`, or `only` names no rule or comes with
/// `enabled = false`.
pub fn resolve(config: &Config, root: &Path, files: &[PathBuf]) -> Result<Resolved> {
    let mut external = config.external.clone();
    let uncited_only = narrowing(&mut external, root, &config.record_prefixes())?;
    let disabled = switches(&mut external, root, &config.record_prefixes())?;
    // A cited switch turns the tool off; an uncited one turns nothing off.
    let off: BTreeSet<&str> = disabled
        .iter()
        .filter(|d| d.problem.is_none())
        .map(|d| d.tool.as_str())
        .collect();
    for tool in &off {
        external.remove(*tool);
    }
    for tool in DETECTED.iter().filter(|t| !off.contains(**t)) {
        let Some((key, scope)) = detected_scope(tool, root, files) else {
            // Nothing found for it: a section that names its own roots still runs; one that only
            // carries facts (or an uncited switch) has nothing to lint.
            let explicit = SCOPE_KEYS
                .iter()
                .any(|k| external.get(*tool).is_some_and(|t| t.contains_key(*k)));
            if !explicit {
                external.remove(*tool);
            }
            continue;
        };
        let table = external.entry((*tool).to_string()).or_default();
        if let Some(key) = key
            && !table.contains_key(key)
        {
            table.insert(
                key.into(),
                toml::Value::Array(scope.into_iter().map(Into::into).collect()),
            );
        }
    }
    let (mut detected, missing) = outside_tools(&mut external, &off, root, files);
    if !external.contains_key("eslint") && !off.contains("eslint") {
        let configs = eslint_configs(root, files);
        if let Some(first) = configs.first() {
            detected.insert("eslint".to_string(), first.clone());
            let roots: Vec<toml::Value> = configs.iter().map(|c| directory(c).into()).collect();
            external.insert(
                "eslint".to_string(),
                toml::Table::from_iter([("roots".into(), roots.into())]),
            );
        }
    }
    let mut config = config.clone();
    config.external = external;
    Ok(Resolved {
        config,
        disabled,
        uncited_only,
        detected,
        missing,
    })
}

/// Add each outside tool that has a file to lint and neither a section nor a cited switch; and
/// name the ones that also need a fact.
fn outside_tools(
    external: &mut BTreeMap<String, toml::Table>,
    off: &BTreeSet<&str>,
    root: &Path,
    files: &[PathBuf],
) -> (BTreeMap<String, PathBuf>, Vec<(&'static str, PathBuf)>) {
    let mut sorted: Vec<&PathBuf> = files.iter().collect();
    sorted.sort();
    let first = |pred: &dyn Fn(&Path) -> bool| sorted.iter().find(|f| pred(f)).map(|f| (*f).clone());
    let mut detected = BTreeMap::new();
    for tool in OUTSIDE_DETECTED {
        if external.contains_key(*tool) || off.contains(tool) {
            continue;
        }
        let cluster = external.get("kustomize");
        let found = first(&|f| match *tool {
            "kustomize" => kustomize::is_kustomization(f),
            "kube-linter" => cluster.is_some_and(|t| kustomize::renders(f, t)),
            "actionlint" => outside::is_workflow_file(f),
            "zizmor" => outside::is_workflow(root, f),
            "shellcheck" => outside::has_shell(root, f),
            "hadolint" => directives::is_dockerfile(f),
            "tflint" => outside::is_terraform(f),
            "checkov" => {
                outside::is_terraform(f)
                    || directives::is_dockerfile(f)
                    || outside::is_workflow_file(f)
                    || cluster.is_some_and(|t| kustomize::renders(f, t))
            }
            "osv-scanner" => outside::is_lockfile(f),
            "trufflehog" => root.join(f).is_file(),
            _ => false,
        });
        if let Some(file) = found {
            let mut table = toml::Table::new();
            if *tool == "checkov" {
                // Terraform of only variables, or of resource types checkov has no check for, is
                // ordinary; checkov still fails on Terraform it cannot parse.
                table.insert("may-evaluate-nothing".into(), vec!["terraform".to_string()].into());
            }
            external.insert((*tool).to_string(), table);
            detected.insert((*tool).to_string(), file);
        }
    }
    let cluster = external.get("kustomize");
    let missing = [
        (
            "kubeconform",
            first(&|f| cluster.is_some_and(|t| kustomize::renders(f, t))),
        ),
        ("squawk", first(&squawk::is_migration)),
    ]
    .into_iter()
    .filter(|(tool, _)| !external.contains_key(*tool) && !off.contains(tool))
    .filter_map(|(tool, file)| Some((tool, file?)))
    .collect();
    (detected, missing)
}

/// Hold `[external.ruff] only` to a cited reason: one that does not qualify takes `only` and
/// `reason` out, and is returned. A cited one keeps both, so a resolved config resolves to itself.
fn narrowing(external: &mut BTreeMap<String, toml::Table>, root: &Path, records: &[String]) -> Result<Option<String>> {
    let Some(table) = external.get_mut("ruff") else {
        return Ok(None);
    };
    if Selection::read(table)?.is_none() {
        return Ok(None);
    }
    if table.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
        bail!("[external.ruff] `only` goes with a Ruff that runs: remove it, or `enabled = false`");
    }
    let reason = match table.get("reason") {
        None => None,
        Some(toml::Value::String(s)) => Some(s.as_str()),
        Some(_) => bail!("[external.ruff] `reason` must be a string"),
    };
    let problem = if reason.is_none() {
        Some("has no `reason` that cites a record".into())
    } else {
        tangle_core::reason::problem(reason, root, records)
    };
    if problem.is_some() {
        table.remove("only");
        table.remove("reason");
    }
    Ok(problem)
}

/// Take the `enabled` and `reason` keys out of every section, returning each tool
/// `enabled = false` names with whether its reason qualifies.
fn switches(
    external: &mut std::collections::BTreeMap<String, toml::Table>,
    root: &Path,
    records: &[String],
) -> Result<Vec<Disabled>> {
    let mut disabled = Vec::new();
    for (name, table) in external {
        let enabled = match table.remove("enabled") {
            None => true,
            Some(toml::Value::Boolean(b)) => b,
            Some(_) => bail!("[external.{name}] `enabled` must be true or false"),
        };
        // The reason for a cited `only` stays beside it ([`narrowing`]).
        let narrowed = name == "ruff" && table.contains_key("only");
        let reason = match (!narrowed).then(|| table.remove("reason")).flatten() {
            None => None,
            Some(toml::Value::String(s)) => Some(s),
            Some(_) => bail!("[external.{name}] `reason` must be a string"),
        };
        match (enabled, reason) {
            (true, Some(_)) => bail!(
                "[external.{name}] `reason` goes with `enabled = false`{}",
                if name == "ruff" { " or `only`" } else { "" }
            ),
            (true, None) => {}
            (false, reason) => disabled.push(Disabled {
                tool: name.clone(),
                problem: tangle_core::reason::problem(reason.as_deref(), root, records),
            }),
        }
    }
    Ok(disabled)
}

/// The keys that name a tool's roots: a section with one runs whatever detection finds.
const SCOPE_KEYS: [&str; 2] = ["roots", "projects"];

/// What detection finds for `tool`: the key its roots go under (none for a tool that lints every
/// file) and those roots; `None` when the repository has nothing for it.
fn detected_scope(tool: &str, root: &Path, files: &[PathBuf]) -> Option<(Option<&'static str>, Vec<String>)> {
    let has = |tools: &[&str]| {
        files
            .iter()
            .any(|f| language_tools(f).is_some_and(|(_, t)| t.iter().any(|x| tools.contains(x))))
    };
    match tool {
        "clippy" | "rustfmt" => {
            let roots = cargo_roots(root, files);
            (has(&["clippy"]) && !roots.is_empty()).then_some((Some("roots"), roots))
        }
        "ruff" | "biome" => has(&[tool]).then_some((None, Vec::new())),
        "ty" => has(&["ty"]).then(|| (Some("roots"), python_roots(files))),
        "tsc" => {
            let projects: Vec<String> = tsconfigs(root, files)
                .into_iter()
                .filter(|p| declares(root, Path::new(p), "typescript"))
                .collect();
            (has(&["tsc"]) && !projects.is_empty()).then_some((Some("projects"), projects))
        }
        _ => None,
    }
}

/// ty's roots: each `pyproject.toml` project with a Python file of its own (a project that
/// only pins tools has nothing for ty, and no environment to resolve it in), or the root when
/// none has one.
fn python_roots(files: &[PathBuf]) -> Vec<String> {
    let projects = crate::ruff::python_projects(files);
    let python: Vec<&PathBuf> = files
        .iter()
        .filter(|f| language_tools(f).is_some_and(|(_, t)| t.contains(&"ty")))
        .collect();
    // A file belongs to the deepest project above it.
    let owner = |f: &Path| {
        projects
            .iter()
            .filter(|p| p.is_empty() || f.starts_with(p.as_str()))
            .max_by_key(|p| p.len())
    };
    let mut roots: Vec<String> = projects
        .iter()
        .filter(|p| python.iter().any(|f| owner(f) == Some(*p)))
        .map(|p| if p.is_empty() { ".".into() } else { p.clone() })
        .collect();
    if roots.is_empty() {
        roots.push(".".into());
    }
    roots
}

/// Each Cargo workspace root: a `Cargo.toml` with `[workspace]`, a package outside every
/// workspace, or one its workspace excludes. A package inside a workspace that neither takes it
/// as a member nor excludes it is no root: cargo refuses to build it there (a test fixture, say).
/// Root-relative, `.` for the root.
#[must_use]
pub fn cargo_roots(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let manifests: Vec<(PathBuf, toml::Table)> = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
        .filter_map(|f| {
            let text = std::fs::read_to_string(root.join(f)).ok()?;
            Some((
                f.parent().unwrap_or(Path::new("")).to_path_buf(),
                toml::from_str(&text).ok()?,
            ))
        })
        .collect();
    let workspaces: Vec<(&Path, &toml::Value)> = manifests
        .iter()
        .filter_map(|(d, t)| Some((d.as_path(), t.get("workspace")?)))
        .collect();
    let mut out: Vec<String> = manifests
        .iter()
        .filter(|(dir, table)| {
            if table.contains_key("workspace") {
                return true;
            }
            // Cargo takes the nearest workspace above a package.
            let nearest = workspaces
                .iter()
                .filter(|(w, _)| dir.starts_with(w) && dir != w)
                .max_by_key(|(w, _)| w.components().count());
            nearest.is_none_or(|(w, ws)| membership(w, ws, dir) == Membership::Excluded)
        })
        .map(|(dir, _)| {
            let s = crate::tools::slash(dir);
            if s.is_empty() { ".".into() } else { s }
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[derive(Debug, PartialEq, Eq)]
enum Membership {
    Member,
    Excluded,
    /// Neither: cargo refuses to build the package where it is.
    Stray,
}

/// How the workspace at `w` takes the package at `dir`: its `exclude` names it, or its
/// `members` globs match it.
fn membership(w: &Path, workspace: &toml::Value, dir: &Path) -> Membership {
    let Ok(rel) = dir.strip_prefix(w) else {
        return Membership::Stray;
    };
    let rel = crate::tools::slash(rel);
    let globs = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| {
                        v.as_str()
                            .map(|s| s.trim_start_matches("./").trim_end_matches('/').to_string())
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let under = |e: &String| rel == *e || rel.starts_with(&format!("{e}/"));
    if globs("exclude").iter().any(under) {
        return Membership::Excluded;
    }
    let matches = |g: &String| {
        globset::GlobBuilder::new(g)
            .literal_separator(true)
            .build()
            .is_ok_and(|g| g.compile_matcher().is_match(&rel))
    };
    if globs("members").iter().any(matches) {
        Membership::Member
    } else {
        Membership::Stray
    }
}

/// The flat configs `eslint` runs under, one per directory, where it is declared and has a
/// source file to lint that no deeper config takes (the config itself aside).
fn eslint_configs(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let is_config = |f: &Path| {
        f.file_stem().is_some_and(|s| s == "eslint.config")
            && language_tools(f).is_some_and(|(_, t)| t.contains(&"tsc"))
    };
    let mut configs: BTreeMap<&Path, &PathBuf> = BTreeMap::new();
    let mut sorted: Vec<&PathBuf> = files.iter().collect();
    sorted.sort();
    for f in sorted {
        if is_config(f) && !tangle_core::conventions::is_record(f) && declares(root, f, "eslint") {
            configs.entry(f.parent().unwrap_or(Path::new(""))).or_insert(f);
        }
    }
    let owners: BTreeSet<&Path> = files
        .iter()
        .filter(|f| !is_config(f) && language_tools(f).is_some_and(|(_, t)| t.contains(&"tsc")))
        .filter_map(|f| f.ancestors().skip(1).find(|d| configs.contains_key(d)))
        .collect();
    configs
        .into_iter()
        .filter(|(dir, _)| owners.contains(dir))
        .map(|(_, f)| f.clone())
        .collect()
}

/// The directory of `file` as a root: `.` for the project's own.
fn directory(file: &Path) -> String {
    match crate::tools::slash(file.parent().unwrap_or(Path::new(""))) {
        d if d.is_empty() => ".".into(),
        d => d,
    }
}

/// Whether a `package.json` at or above `config`'s directory declares `package`: a repository
/// that does not cannot run the tool, so it is not detected there.
fn declares(root: &Path, config: &Path, package: &str) -> bool {
    let mut dir = config.parent();
    while let Some(d) = dir {
        let declared = std::fs::read_to_string(root.join(d).join("package.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .is_some_and(|pkg| {
                ["dependencies", "devDependencies", "peerDependencies"]
                    .iter()
                    .any(|k| pkg.get(*k).and_then(|v| v.get(package)).is_some())
            });
        if declared {
            return true;
        }
        dir = d.parent();
    }
    false
}

static TRAILING_COMMA: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r",(\s*[}\]])").expect("regex"));

/// A tsconfig read as JSON with comments and trailing commas, as tsc reads it.
fn jsonc(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&TRAILING_COMMA.replace_all(&strip_comments(text), "$1")).ok()
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// `text` without its `//` and `/* */` comments; strings are kept whole.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('"', _) => copy_string(&mut chars, &mut out),
            ('/', Some('/')) => while chars.next_if(|n| *n != '\n').is_some() {},
            ('/', Some('*')) => skip_block_comment(&mut chars),
            _ => out.push(c),
        }
    }
    out
}

/// Copy a string literal whose opening quote was just read, escapes and all.
fn copy_string(chars: &mut Chars<'_>, out: &mut String) {
    out.push('"');
    while let Some(c) = chars.next() {
        out.push(c);
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return,
            _ => {}
        }
    }
}

/// Skip a block comment whose `/` was just read.
fn skip_block_comment(chars: &mut Chars<'_>) {
    chars.next();
    let mut last = ' ';
    for n in chars.by_ref() {
        if last == '*' && n == '/' {
            return;
        }
        last = n;
    }
}

/// tsc's projects: each `tsconfig.json`, root-relative. A solution-style one (`"files": []` and
/// no `include`) checks nothing itself; the projects its `references` name take its place (Vite's
/// `tsconfig.app.json` and `tsconfig.node.json`).
fn tsconfigs(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let listed: BTreeSet<String> = files.iter().map(|f| crate::tools::slash(f)).collect();
    let mut out = BTreeSet::new();
    for f in files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "tsconfig.json"))
    {
        let Ok(text) = std::fs::read_to_string(root.join(f)) else {
            continue;
        };
        // tsc reports a tsconfig it cannot parse.
        let solution = jsonc(&text).filter(|c| {
            c.get("files").and_then(|v| v.as_array()).is_some_and(Vec::is_empty) && c.get("include").is_none()
        });
        match solution {
            None => {
                out.insert(crate::tools::slash(f));
            }
            Some(config) => out.extend(references(f, &config, &listed)),
        }
    }
    out.into_iter().collect()
}

/// The projects a solution-style tsconfig at `f` references, other than `tsconfig.json` files
/// (each is found on its own, solution or not).
fn references(f: &Path, config: &serde_json::Value, listed: &BTreeSet<String>) -> Vec<String> {
    let dir = f.parent().unwrap_or(Path::new(""));
    let paths = config
        .get("references")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten();
    paths
        .filter_map(|r| r.get("path")?.as_str())
        .map(|path| {
            let target = normalize(&dir.join(path));
            let target = if target.extension().is_some_and(|e| e == "json") {
                target
            } else {
                target.join("tsconfig.json")
            };
            crate::tools::slash(&target)
        })
        .filter(|t| listed.contains(t) && t != "tsconfig.json" && !t.ends_with("/tsconfig.json"))
        .collect()
}

/// `a/./b/../c` as `a/c`, without touching the file system.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[(&str, &str)]) -> (PathBuf, Vec<PathBuf>) {
        let dir = std::env::temp_dir().join(format!("tangle-detect-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (p, text) in files {
            let path = dir.join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        (dir, files.iter().map(|(p, _)| PathBuf::from(p)).collect())
    }

    #[test]
    fn each_language_gets_its_tools_with_detected_roots() {
        let (dir, files) = tree(
            "all",
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = [\"./crates/*\"]\nexclude = [\"tools/gen\"]\n",
                ),
                ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
                ("crates/a/src/lib.rs", ""),
                // Excluded from the workspace: a root of its own.
                ("tools/gen/Cargo.toml", "[package]\nname = \"gen\"\n"),
                // Neither member nor excluded: cargo refuses it, so no root.
                ("tests/fixtures/x/Cargo.toml", "[package]\nname = \"x\"\n"),
                ("tools/gen/src/main.rs", ""),
                ("svc/pyproject.toml", "[project]\nname = \"svc\"\n"),
                ("svc/app.py", ""),
                // Pins tools, holds no Python: nothing for ty.
                ("infra/lint/pyproject.toml", "[project]\nname = \"lint\"\n"),
                ("web/tsconfig.json", "{ \"include\": [\"src\"] }"),
                ("web/src/a.ts", ""),
                ("package.json", "{ \"devDependencies\": { \"typescript\": \"5\" } }"),
                // Vite's layout: a solution whose references are not named tsconfig.json.
                (
                    "app/tsconfig.json",
                    "{\n  // solution\n  \"files\": [],\n  \"references\": [{ \"path\": \"./tsconfig.app.json\" }, { \"path\": \"./tsconfig.node.json\" },],\n}\n",
                ),
                ("app/tsconfig.app.json", "{ \"include\": [\"src\"] }"),
                ("app/tsconfig.node.json", "{ \"include\": [\"vite.config.ts\"] }"),
                // `files: []` with an include is a real project.
                ("lib/tsconfig.json", "{ \"files\": [], \"include\": [\"src\"] }"),
                (
                    "tsconfig.json",
                    "{ \"files\": [], \"references\": [{ \"path\": \"web\" }] }",
                ),
            ],
        );
        let r = resolve(&Config::default(), &dir, &files).unwrap();
        let ext = &r.config.external;
        let roots = |t: &str, k: &str| -> Vec<String> {
            ext[t][k]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect()
        };
        // `tools/gen` is no member of the root workspace: it is a root of its own.
        assert_eq!(roots("clippy", "roots"), [".", "tools/gen"]);
        assert_eq!(roots("rustfmt", "roots"), [".", "tools/gen"]);
        assert_eq!(roots("ty", "roots"), ["svc"]);
        // The solution-style root tsconfig is left to its references.
        assert_eq!(
            roots("tsc", "projects"),
            [
                "app/tsconfig.app.json",
                "app/tsconfig.node.json",
                "lib/tsconfig.json",
                "web/tsconfig.json"
            ]
        );
        assert!(ext["ruff"].is_empty() && ext["biome"].is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_section_keeps_its_roots_and_a_cited_switch_turns_a_tool_off() {
        let (dir, files) = tree(
            "sections",
            &[
                (".minerva/knowledge/2026-12-14-decision-no-ty.md", "# no ty\n"),
                ("a.py", ""),
                ("b.ts", ""),
            ],
        );
        let config: Config = toml::from_str(
            r#"
[external.ty]
roots = ["lib"]
[external.biome]
enabled = false
reason = "the frontend is checked by its own pipeline today (.minerva/knowledge/2026-12-14-decision-no-ty.md)"
[external.ruff]
enabled = false
reason = "later"
"#,
        )
        .unwrap();
        let r = resolve(&config, &dir, &files).unwrap();
        let ext = &r.config.external;
        assert_eq!(ext["ty"]["roots"].as_array().unwrap().len(), 1);
        assert!(!ext.contains_key("biome") && r.cited_off("biome"));
        // An uncited switch turns nothing off, and says why.
        assert!(ext.contains_key("ruff") && !r.cited_off("ruff"));
        assert!(r.disabled.iter().any(|d| d.tool == "ruff" && d.problem.is_some()));
        assert!(!ext["ruff"].contains_key("enabled"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_section_for_a_language_not_found_runs_nothing() {
        let (dir, files) = tree(
            "absent",
            &[
                ("a.py", ""),
                // TypeScript files and a tsconfig, but no package declares typescript.
                ("web/tsconfig.json", "{}"),
                ("web/a.ts", ""),
            ],
        );
        let config: Config = toml::from_str(
            "[external.rustfmt.style]\nmax_width = 120\n[external.tsc]\nenabled = false\nreason = \"later\"\n[external.clippy]\nroots = [\"gen\"]\n",
        )
        .unwrap();
        let r = resolve(&config, &dir, &files).unwrap();
        let ext = &r.config.external;
        // Facts alone, and an uncited switch, have nothing to lint; named roots still run.
        assert!(!ext.contains_key("rustfmt") && !ext.contains_key("tsc"), "{ext:?}");
        assert!(ext.contains_key("clippy"));
        assert!(r.disabled.iter().any(|d| d.tool == "tsc" && d.problem.is_some()));
        assert!(ext.contains_key("ruff") && ext.contains_key("biome"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tsconfig_is_read_as_tsc_reads_it() {
        let v = jsonc("{\n  // \"files\": [],\n  \"include\": [\"https://x/*\"], /* c */\n}").unwrap();
        assert!(v.get("files").is_none());
        assert_eq!(v["include"][0], "https://x/*");
    }

    #[test]
    fn no_language_linter_is_detected_without_source_files() {
        let (dir, files) = tree("none", &[("README.md", ""), ("tsconfig.json", "{}")]);
        let r = resolve(&Config::default(), &dir, &files).unwrap();
        // trufflehog reads every file.
        assert_eq!(r.config.external.keys().collect::<Vec<_>>(), ["trufflehog"]);
        assert_eq!(r.missing.len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The outside tools detected for one file, trufflehog aside, and the tools that need a fact.
    fn outside_of(name: &str, file: &str, text: &str) -> (Vec<String>, Vec<&'static str>) {
        let (dir, files) = tree(name, &[(file, text)]);
        let r = resolve(&Config::default(), &dir, &files).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        for (tool, first) in &r.detected {
            assert_eq!(first, Path::new(file), "{tool}");
            assert!(r.config.external.contains_key(tool));
        }
        (
            r.detected.into_keys().filter(|t| t != "trufflehog").collect(),
            r.missing.into_iter().map(|(t, _)| t).collect(),
        )
    }

    #[test]
    fn an_outside_tool_is_detected_from_the_files_it_lints() {
        let composite = "runs:\n  using: composite\n  steps:\n    - run: ls\n      shell: bash\n";
        let cases: &[(&str, &str, &[&str], &[&str])] = &[
            (
                ".github/workflows/ci.yml",
                "on: push\n",
                &["actionlint", "checkov", "zizmor"],
                &[],
            ),
            (".github/workflows/README.md", "", &[], &[]),
            ("a/action.yml", composite, &["shellcheck", "zizmor"], &[]),
            ("a/action.yml", "runs:\n  using: node20\n", &["zizmor"], &[]),
            // Unreadable, so shellcheck says so.
            (
                "a/action.yml",
                "runs:\n  - : {{ x }\n bad\n",
                &["shellcheck", "zizmor"],
                &[],
            ),
            // Some other tool's action.yml.
            ("config/action.yml", "name: x\n", &[], &[]),
            ("bin/run", "#!/usr/bin/env bash\n", &["shellcheck"], &[]),
            ("bin/notes", "text\n", &[], &[]),
            ("app/Dockerfile.dev", "", &["checkov", "hadolint"], &[]),
            ("app/Dockerfile.dockerignore", "", &[], &[]),
            ("docs/Dockerfile.md", "", &[], &[]),
            ("src/DockerfileParser.java", "", &[], &[]),
            ("app/Dockerfile-api", "", &["checkov", "hadolint"], &[]),
            ("infra/main.tf", "", &["checkov", "tflint"], &[]),
            ("web/package-lock.json", "{}", &["osv-scanner"], &[]),
            (
                "k8s/kustomization.yaml",
                "",
                &["checkov", "kube-linter", "kustomize"],
                &["kubeconform"],
            ),
            ("db/migrations/0001.sql", "", &[], &["squawk"]),
            ("db/seed.sql", "", &[], &[]),
        ];
        for (i, (file, text, detected, missing)) in cases.iter().enumerate() {
            let (d, m) = outside_of(&format!("outside-{i}"), file, text);
            assert_eq!(
                (d.as_slice(), m.as_slice()),
                (to_strings(detected).as_slice(), *missing),
                "{file}"
            );
        }
    }

    fn to_strings(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn a_section_is_left_as_written_and_a_cited_switch_takes_what_depends_on_it() {
        let (dir, files) = tree(
            "outside-sections",
            &[
                ("records/off.md", "# off\n"),
                ("k8s/kustomization.yaml", ""),
                ("infra/main.tf", ""),
                ("db/migrations/0001.sql", ""),
            ],
        );
        let read = |text: &str| {
            let config: Config = toml::from_str(&format!("records = [\"records/\"]\n{text}")).unwrap();
            resolve(&config, &dir, &files).unwrap()
        };
        let r = read("[external.checkov]\n[external.kubeconform]\nkubernetes-version = \"1.36.0\"\n");
        assert!(r.config.external["checkov"].is_empty() && !r.detected.contains_key("checkov"));
        assert_eq!(r.missing, [("squawk", PathBuf::from("db/migrations/0001.sql"))]);
        // Detected, checkov accepts Terraform it has no check for.
        assert!(read("").config.external["checkov"].contains_key("may-evaluate-nothing"));

        let off = |tool: &str| {
            format!(
                "[external.{tool}]\nenabled = false\nreason = \"the platform team checks this elsewhere (records/off.md)\"\n"
            )
        };
        let r = read(&format!("{}{}", off("kustomize"), off("squawk")));
        assert!(r.missing.is_empty(), "{:?}", r.missing);
        assert_eq!(
            r.detected.keys().collect::<Vec<_>>(),
            ["checkov", "tflint", "trufflehog"],
            "nothing reads a cluster nobody renders"
        );
        // Kustomizations outside `under` are not rendered.
        let r = read("[external.kustomize]\nunder = [\"deploy\"]\n");
        assert!(!r.detected.contains_key("kube-linter") && r.missing.len() == 1, "{r:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
