//! Finding a repository's own install of a native linter and holding it to the lockfile.
//!
//! tangle never fetches these tools. It runs what the repository installed (`node_modules`, the
//! project venv, the Rust toolchain) and fails, with the install command to run, when the
//! install is missing or its version is not the one the lockfile records.

use anyhow::{Context, Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A located tool: what to execute and the version found.
#[derive(Debug, Clone)]
pub struct Installed {
    pub program: PathBuf,
    /// Arguments that come before the tool's own (`cargo clippy` is `cargo` + `clippy`).
    pub prefix: Vec<String>,
    pub version: String,
}

/// `dir` and its ancestors up to and including `root`.
fn upward<'a>(dir: &'a Path, root: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors().take_while(move |d| d.starts_with(root))
}

fn rel(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A Node tool: `node_modules/.bin/<bin>` nearest `dir`, whose package `pkg` must be the
/// version `package-lock.json` or `pnpm-lock.yaml` records.
pub fn node(root: &Path, dir: &Path, bin: &str, pkg: &str) -> Result<Installed> {
    let modules = upward(dir, root)
        .map(|d| d.join("node_modules"))
        .find(|m| m.join(".bin").join(bin).exists())
        .ok_or_else(|| {
            anyhow!(
                "{bin} is not installed for {} (no node_modules/.bin/{bin}): install the repository's dependencies (`npm ci` or `pnpm install --frozen-lockfile`)",
                display_dir(dir, root)
            )
        })?;
    let manifest = modules.join(pkg).join("package.json");
    let text = std::fs::read_to_string(&manifest).with_context(|| format!("cannot read {}", manifest.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let version = json["version"]
        .as_str()
        .ok_or_else(|| anyhow!("{} has no version", manifest.display()))?
        .to_string();
    let importer = modules.parent().expect("node_modules has a parent");
    let locked = upward(importer, root).find_map(|d| {
        let npm = d.join("package-lock.json");
        let pnpm = d.join("pnpm-lock.yaml");
        if npm.is_file() {
            Some(npm_locked(&npm, d, &modules.join(pkg)).map(|v| ("package-lock.json", v)))
        } else if pnpm.is_file() {
            Some(pnpm_locked(&pnpm, d, importer, pkg).map(|v| ("pnpm-lock.yaml", v)))
        } else {
            None
        }
    });
    match locked {
        None => bail!(
            "{pkg} has no lockfile (package-lock.json or pnpm-lock.yaml) at or above {}",
            rel(importer, root)
        ),
        Some(Err(e)) => return Err(e),
        Some(Ok((file, Some(want)))) if want != version => bail!(
            "{pkg} {version} is installed but {file} locks {want}: install the locked dependencies (`npm ci` or `pnpm install --frozen-lockfile`)"
        ),
        Some(Ok((file, None))) => bail!("{file} does not lock {pkg}: add it to the repository's dev dependencies"),
        Some(Ok(_)) => {}
    }
    Ok(Installed {
        program: modules.join(".bin").join(bin),
        prefix: Vec::new(),
        version,
    })
}

/// `packages["<path of the package dir from the lockfile's dir>"].version`.
fn npm_locked(lockfile: &Path, lock_dir: &Path, package_dir: &Path) -> Result<Option<String>> {
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(lockfile)?)
        .with_context(|| format!("cannot parse {}", lockfile.display()))?;
    let key = rel(package_dir, lock_dir);
    Ok(json["packages"][key.as_str()]["version"].as_str().map(str::to_string))
}

/// `importers["<importer dir>"].{dev,,optional}Dependencies[pkg].version`, before any
/// `(peer@x)` suffix.
fn pnpm_locked(lockfile: &Path, lock_dir: &Path, importer: &Path, pkg: &str) -> Result<Option<String>> {
    use tangle_select::doc::{Format, parse};
    let text = std::fs::read_to_string(lockfile)?;
    let docs = parse(&text, Format::Yaml).with_context(|| format!("cannot parse {}", lockfile.display()))?;
    let key = match rel(importer, lock_dir) {
        k if k.is_empty() => ".".to_string(),
        k => k,
    };
    let Some(imp) = docs.first().and_then(|d| d.get("importers")).and_then(|i| i.get(&key)) else {
        return Ok(None);
    };
    Ok(["devDependencies", "dependencies", "optionalDependencies"]
        .iter()
        .find_map(|section| imp.get(section)?.get(pkg)?.get("version")?.text())
        .map(|v| v.split('(').next().unwrap_or(v).to_string()))
}

/// A Python tool in the project's virtual environment nearest `dir`, which must be the
/// version `uv.lock` records.
pub fn python(root: &Path, dir: &Path, bin: &str) -> Result<Installed> {
    let exe = if cfg!(windows) {
        format!("{bin}.exe")
    } else {
        bin.to_string()
    };
    let scripts = if cfg!(windows) { "Scripts" } else { "bin" };
    let venv = upward(dir, root)
        .map(|d| d.join(".venv"))
        .find(|v| v.join(scripts).join(&exe).exists());
    let Some(venv) = venv else {
        bail!(
            "{bin} is not installed for {} (no .venv/{scripts}/{exe}): run `uv sync --locked` there",
            display_dir(dir, root)
        );
    };
    let program = venv.join(scripts).join(&exe);
    let out = Command::new(&program)
        .arg("--version")
        .output()
        .with_context(|| format!("cannot run {}", program.display()))?;
    // `ruff 0.15.4`, `ty 0.0.19 (ae10022c2 2026-02-26)`
    let printed = String::from_utf8_lossy(&out.stdout);
    let version = printed
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| anyhow!("{bin} --version printed {printed:?}"))?
        .to_string();
    let project = venv.parent().expect("a venv has a parent");
    let lock = upward(project, root)
        .map(|d| d.join("uv.lock"))
        .find(|l| l.is_file())
        .ok_or_else(|| anyhow!("{bin} has no uv.lock at or above {}", display_dir(project, root)))?;
    let table: toml::Table =
        toml::from_str(&std::fs::read_to_string(&lock)?).with_context(|| format!("cannot parse {}", lock.display()))?;
    let want = table
        .get("package")
        .and_then(|p| p.as_array())
        .and_then(|ps| {
            ps.iter()
                .find(|p| p.get("name").and_then(|n| n.as_str()) == Some(bin))
                .and_then(|p| p.get("version")?.as_str())
        })
        .ok_or_else(|| {
            anyhow!(
                "{} does not lock {bin}: add it to the project's dev dependencies",
                rel(&lock, root)
            )
        })?;
    if want != version {
        bail!(
            "{bin} {version} is installed but {} locks {want}: run `uv sync --locked`",
            rel(&lock, root)
        );
    }
    Ok(Installed {
        program,
        prefix: Vec::new(),
        version,
    })
}

/// `cargo <subcommand>` under the toolchain rustup picks for `dir`. When a
/// `rust-toolchain.toml` pins a version, `rustc` must report it.
pub fn cargo(root: &Path, dir: &Path, subcommand: &str) -> Result<Installed> {
    let version = |program: &str| -> Result<String> {
        let out = Command::new(program)
            .arg("--version")
            .current_dir(dir)
            .output()
            .with_context(|| format!("cannot run {program}: install Rust with rustup"))?;
        if !out.status.success() {
            bail!(
                "{program} --version failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_string())
    };
    let rustc = version("rustc")?;
    let pinned = upward(dir, root).find_map(|d| {
        ["rust-toolchain.toml", "rust-toolchain"]
            .iter()
            .map(|f| d.join(f))
            .find(|f| f.is_file())
    });
    if let Some(file) = pinned {
        let text = std::fs::read_to_string(&file)?;
        let channel = toml::from_str::<toml::Table>(&text)
            .ok()
            .and_then(|t| t.get("toolchain")?.get("channel")?.as_str().map(str::to_string))
            .unwrap_or_else(|| text.trim().to_string());
        let is_version = channel.chars().next().is_some_and(|c| c.is_ascii_digit());
        if is_version && !(rustc == channel || rustc.starts_with(&format!("{channel}."))) {
            bail!(
                "rustc {rustc} runs but {} pins {channel}: run `rustup toolchain install {channel}`",
                rel(&file, root)
            );
        }
    }
    Ok(Installed {
        program: PathBuf::from("cargo"),
        prefix: vec![subcommand.to_string()],
        version: rustc,
    })
}

fn display_dir(dir: &Path, root: &Path) -> String {
    let r = rel(dir, root);
    if r.is_empty() { ".".into() } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tangle-install-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (p, text) in files {
            let path = dir.join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn node_tools_match_the_npm_lockfile() {
        let root = tree(
            "npm",
            &[
                ("node_modules/.bin/eslint", ""),
                ("node_modules/eslint/package.json", r#"{"version": "9.39.4"}"#),
                ("packages/web/node_modules/.bin/tsc", ""),
                (
                    "packages/web/node_modules/typescript/package.json",
                    r#"{"version": "7.0.2"}"#,
                ),
                (
                    "package-lock.json",
                    r#"{"packages": {"node_modules/eslint": {"version": "9.39.4"}, "packages/web/node_modules/typescript": {"version": "7.0.1"}}}"#,
                ),
            ],
        );
        let web = root.join("packages/web");
        // The nearest install wins: the root's eslint serves a package without its own.
        let eslint = node(&root, &web, "eslint", "eslint").unwrap();
        assert_eq!(eslint.version, "9.39.4");
        assert!(eslint.program.ends_with("node_modules/.bin/eslint"));
        let err = node(&root, &web, "tsc", "typescript").unwrap_err().to_string();
        assert!(
            err.contains("typescript 7.0.2 is installed but package-lock.json locks 7.0.1"),
            "{err}"
        );
        let err = node(&root, &web, "biome", "@biomejs/biome").unwrap_err().to_string();
        assert!(err.contains("biome is not installed for packages/web"), "{err}");
    }

    #[test]
    fn node_tools_match_the_pnpm_lockfile() {
        let root = tree(
            "pnpm",
            &[
                ("node_modules/.bin/eslint", ""),
                ("node_modules/eslint/package.json", r#"{"version": "10.15.0"}"#),
                (
                    "pnpm-lock.yaml",
                    "lockfileVersion: '9.0'\nimporters:\n  .:\n    devDependencies:\n      eslint:\n        specifier: ^10\n        version: 10.15.0(jiti@2.7.0)\n",
                ),
            ],
        );
        assert_eq!(node(&root, &root, "eslint", "eslint").unwrap().version, "10.15.0");
    }

    #[test]
    fn python_tools_need_the_venv() {
        let root = tree("py", &[("svc/uv.lock", "version = 1\n")]);
        let err = python(&root, &root.join("svc"), "ruff").unwrap_err().to_string();
        assert!(err.contains("ruff is not installed for svc"), "{err}");
    }
}
