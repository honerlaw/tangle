//! A project as tsc resolves it, and as tsgolint must see it.

use crate::catalog::Unavailable;
use crate::paths::{normalize, project_path, slash};
use crate::tools::{TSC_STRICT, tail};
use crate::{install, tsconfig};
use anyhow::{Context as _, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// One project as tsc resolves it.
pub(super) struct Project {
    /// Its files, root-relative.
    pub(super) files: BTreeSet<String>,
    /// The paths tsgolint may read it by, and its tsconfig with tsc's flags set.
    pub(super) strict: ([String; 2], String),
}

/// What `tsc --showConfig` prints.
#[derive(Deserialize)]
struct Shown {
    #[serde(default, rename = "compilerOptions")]
    options: Map<String, Value>,
    #[serde(default)]
    files: Vec<String>,
}

pub(super) fn read(root: &Path, project: &str) -> Result<Project> {
    let file = root.join(project);
    let dir = file.parent().unwrap_or(root);
    // Without the repository's packages every import is an untyped value, and every use of one a
    // false finding: the install must be there, at the locked version, as for tsc's own run.
    let tsc = install::node(root, dir, "tsc", "typescript")?;
    let out = Command::new(&tsc.program)
        .args(["--showConfig", "-p"])
        .arg(&file)
        .current_dir(dir)
        .output()
        .map_err(|e| Unavailable(format!("cannot run {}: {e}", tsc.program.display())))?;
    let printed = String::from_utf8_lossy(&out.stdout);
    let shown: Shown = match serde_json::from_str(printed.trim()) {
        Ok(shown) if out.status.success() => shown,
        _ => bail!(
            "tsc cannot read the project: {}",
            tail(&String::from_utf8_lossy(&out.stderr), &printed)
        ),
    };
    let at = Path::new(project).parent().unwrap_or(Path::new(""));
    let files = shown
        .files
        .iter()
        .map(|f| {
            let f = Path::new(f);
            if f.is_absolute() {
                slash(&project_path(&f.to_string_lossy(), dir, root))
            } else {
                slash(&normalize(&at.join(f)))
            }
        })
        .collect();
    let on = |flag: &str| shown.options.get(flag) == Some(&Value::Bool(true));
    let emit = match (on("composite"), on("noEmit")) {
        (false, _) => Some(false),
        // A base tangle also writes `noEmit` into must not give it to this one.
        (true, false) => Some(true),
        (true, true) => None,
    };
    let text = std::fs::read_to_string(&file).with_context(|| format!("cannot read {project}"))?;
    Ok(Project {
        files,
        strict: (names(root, project)?, strict(&text, emit)?),
    })
}

/// The paths tsgolint may read a tsconfig by: it resolves the directory it runs in, and not a
/// tsconfig that is itself a symlink.
fn names(root: &Path, project: &str) -> Result<[String; 2]> {
    let resolve = |p: &Path| p.canonicalize().with_context(|| format!("cannot resolve {project}"));
    Ok([
        slash(&resolve(&root.join(project))?),
        slash(&resolve(root)?.join(project)),
    ])
}

/// The tsconfig of a project that is referenced and not linted, with its emit left on whatever base
/// it extends, unless it says otherwise itself. `None` when there is nothing to change.
pub(super) fn referenced(root: &Path, project: &str) -> Option<([String; 2], String)> {
    let mut config = tsconfig::jsonc(&std::fs::read_to_string(root.join(project)).ok()?)?;
    let options = config
        .as_object_mut()?
        .entry("compilerOptions")
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    if options.contains_key("noEmit") {
        return None;
    }
    options.insert("noEmit".into(), json!(false));
    Some((names(root, project).ok()?, config.to_string()))
}

/// A tsconfig with every flag tangle passes tsc set in it. `--noEmit` is one of them (without it
/// an `outDir` with no `rootDir` is a config error), but a project that references this one may
/// not find its emit disabled, which is what `composite` is for. `emit` says which to write.
fn strict(text: &str, emit: Option<bool>) -> Result<String> {
    let mut config = tsconfig::jsonc(text).ok_or_else(|| anyhow!("the tsconfig is not JSON"))?;
    let object = config
        .as_object_mut()
        .ok_or_else(|| anyhow!("the tsconfig is not a JSON object"))?;
    let options = object
        .entry("compilerOptions")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| anyhow!("the tsconfig's compilerOptions is not an object"))?;
    for (flag, value, _) in TSC_STRICT {
        options.insert(flag.trim_start_matches("--").into(), json!(*value != Some("false")));
    }
    if let Some(emit) = emit {
        options.insert("noEmit".into(), json!(!emit));
    }
    Ok(config.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tsconfig_gets_every_flag_tsc_is_given() {
        let text = "{\n  // base\n  \"extends\": \"./base.json\",\n  \"compilerOptions\": { \"strict\": false, \"lib\": [\"es2024\"], },\n}\n";
        let cfg: Value = serde_json::from_str(&strict(text, Some(false)).unwrap()).unwrap();
        assert_eq!(cfg["extends"], "./base.json");
        let options = cfg["compilerOptions"].as_object().unwrap();
        assert_eq!(options["lib"], json!(["es2024"]));
        for (flag, value, _) in TSC_STRICT {
            assert_eq!(options[&flag[2..]], json!(*value != Some("false")), "{flag}");
        }
        assert_eq!(options["noEmit"], true);
        // A project another references must keep its emit.
        let composite: Value = serde_json::from_str(&strict("{}", Some(true)).unwrap()).unwrap();
        assert_eq!(composite["compilerOptions"]["noEmit"], false);
        assert_eq!(composite["compilerOptions"]["strict"], true);
        assert!(strict("[]", None).is_err() && strict("{", None).is_err());
    }
}
