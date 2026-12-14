//! Language detection: the language linters a repository gets without naming them. Rust gets
//! clippy and rustfmt per Cargo workspace root; Python gets Ruff over every Python file and ty
//! per project; TypeScript and JavaScript get Biome over every such file and tsc per
//! `tsconfig.json`. An `[external.<tool>]` section supplies facts and may set the roots
//! detection would choose; `enabled = false` with a reason citing a record switches a tool off.

use anyhow::{Result, bail};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tangle_core::Config;

/// The tools detection enables, in the order a report lists them.
pub const DETECTED: &[&str] = &["clippy", "rustfmt", "ruff", "ty", "biome", "tsc"];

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
/// When an `[external.<tool>]` section's `enabled` or `reason` has the wrong type, or a reason
/// comes without `enabled = false`.
pub fn resolve(config: &Config, root: &Path, files: &[PathBuf]) -> Result<Resolved> {
    let mut external = config.external.clone();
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
    let mut config = config.clone();
    config.external = external;
    Ok(Resolved { config, disabled })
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
        let reason = match table.remove("reason") {
            None => None,
            Some(toml::Value::String(s)) => Some(s),
            Some(_) => bail!("[external.{name}] `reason` must be a string"),
        };
        match (enabled, reason) {
            (true, Some(_)) => bail!("[external.{name}] `reason` goes with `enabled = false`"),
            (true, None) => {}
            (false, reason) => disabled.push(Disabled {
                tool: name.clone(),
                problem: tangle_core::exempt::reason_problem(reason.as_deref(), root, records),
            }),
        }
    }
    Ok(disabled)
}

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
            let projects = tsconfigs(root, files);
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

/// Each Cargo workspace root: a `Cargo.toml` with `[workspace]`, or one that no enclosing
/// workspace takes as a member. Root-relative, `.` for the root.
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
            table.contains_key("workspace")
                || !workspaces
                    .iter()
                    .any(|(w, ws)| dir.starts_with(w) && dir != w && member(w, ws, dir))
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

/// Whether the workspace at `w` takes the package at `dir` as a member: its `members` globs
/// match and its `exclude` does not name it.
fn member(w: &Path, workspace: &toml::Value, dir: &Path) -> bool {
    let Ok(rel) = dir.strip_prefix(w) else {
        return false;
    };
    let rel = crate::tools::slash(rel);
    let globs = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim_end_matches('/').to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let matches = |g: &String| {
        globset::GlobBuilder::new(g)
            .literal_separator(true)
            .build()
            .is_ok_and(|g| g.compile_matcher().is_match(&rel))
    };
    globs("members").iter().any(matches) && !globs("exclude").iter().any(|e| rel.starts_with(e.as_str()))
}

/// Each `tsconfig.json`, root-relative, except a solution-style one (`"files": []`) that only
/// lists references: those are found on their own.
fn tsconfigs(root: &Path, files: &[PathBuf]) -> Vec<String> {
    static SOLUTION: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#""files"\s*:\s*\[\s*\]"#).expect("regex"));
    let mut out: Vec<String> = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "tsconfig.json"))
        .filter(|f| std::fs::read_to_string(root.join(f)).is_ok_and(|text| !SOLUTION.is_match(&text)))
        .map(|f| crate::tools::slash(f))
        .collect();
    out.sort();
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
                ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
                ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
                ("crates/a/src/lib.rs", ""),
                ("tools/gen/Cargo.toml", "[package]\nname = \"gen\"\n"),
                ("tools/gen/src/main.rs", ""),
                ("svc/pyproject.toml", "[project]\nname = \"svc\"\n"),
                ("svc/app.py", ""),
                // Pins tools, holds no Python: nothing for ty.
                ("infra/lint/pyproject.toml", "[project]\nname = \"lint\"\n"),
                ("web/tsconfig.json", "{ \"include\": [\"src\"] }"),
                ("web/src/a.ts", ""),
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
        assert_eq!(roots("tsc", "projects"), ["web/tsconfig.json"]);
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
    fn nothing_is_detected_without_source_files() {
        let (dir, files) = tree("none", &[("README.md", ""), ("tsconfig.json", "{}")]);
        let r = resolve(&Config::default(), &dir, &files).unwrap();
        assert!(r.config.external.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
