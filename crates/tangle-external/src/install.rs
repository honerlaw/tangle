//! Finding a repository's own install of a native linter (ESLint, tsc, cargo) and holding it to
//! the lockfile; and reading which version of a tool a lockfile records.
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
    // pnpm writes a package's `.bin` shims for tools it does not install there itself: the
    // install is the node_modules that holds both the shim and the package.
    let modules = upward(dir, root)
        .map(|d| d.join("node_modules"))
        .find(|m| m.join(".bin").join(bin).exists() && m.join(pkg).join("package.json").is_file())
        .ok_or_else(|| {
            let shim = upward(dir, root).any(|d| d.join("node_modules/.bin").join(bin).exists());
            anyhow!(
                "{bin} is not installed for {} ({}): install the repository's dependencies (`npm ci` or `pnpm install --frozen-lockfile`)",
                display_dir(dir, root),
                if shim {
                    format!("node_modules/.bin/{bin} is there, but no node_modules beside it holds {pkg}")
                } else {
                    format!("no node_modules/.bin/{bin}")
                }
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
/// `(peer@x)` suffix. With a `packageManager` field pnpm 12 writes two documents, the first
/// locking pnpm itself under the same `.` importer, so every document is read.
fn pnpm_locked(lockfile: &Path, lock_dir: &Path, importer: &Path, pkg: &str) -> Result<Option<String>> {
    use tangle_select::doc::{Format, parse};
    let text = std::fs::read_to_string(lockfile)?;
    let docs = parse(&text, Format::Yaml).with_context(|| format!("cannot parse {}", lockfile.display()))?;
    let key = match rel(importer, lock_dir) {
        k if k.is_empty() => ".".to_string(),
        k => k,
    };
    Ok(docs
        .iter()
        .filter_map(|d| d.get("importers")?.get(&key))
        .find_map(|imp| {
            ["devDependencies", "dependencies", "optionalDependencies"]
                .iter()
                .find_map(|section| imp.get(section)?.get(pkg)?.get("version")?.text())
        })
        .map(|v| v.split('(').next().unwrap_or(v).to_string()))
}

/// The version of `pkg` the lockfile at or above `importer` (a directory holding a
/// `package.json`) records for it, or `None` when no lockfile locks it.
pub fn npm_lock_version(root: &Path, importer: &Path, pkg: &str) -> Option<String> {
    upward(importer, root).find_map(|d| {
        let npm = d.join("package-lock.json");
        let pnpm = d.join("pnpm-lock.yaml");
        if npm.is_file() {
            // npm hoists to the root's node_modules unless two versions collide.
            [
                importer.join("node_modules").join(pkg),
                d.join("node_modules").join(pkg),
            ]
            .iter()
            .find_map(|m| npm_locked(&npm, d, m).ok().flatten())
        } else if pnpm.is_file() {
            pnpm_locked(&pnpm, d, importer, pkg).ok().flatten()
        } else {
            None
        }
    })
}

/// The version of `pkg` the `uv.lock` at or above `project` records, or `None`.
/// The version of `pkg` recorded by the nearest `uv.lock` or `poetry.lock` (both list
/// `[[package]]` tables with `name` and `version`) from `project` up to `root`.
pub fn uv_lock_version(root: &Path, project: &Path, pkg: &str) -> Option<String> {
    let lock = upward(project, root)
        .flat_map(|d| [d.join("uv.lock"), d.join("poetry.lock")])
        .find(|l| l.is_file())?;
    let table: toml::Table = toml::from_str(&std::fs::read_to_string(&lock).ok()?).ok()?;
    table.get("package")?.as_array()?.iter().find_map(|p| {
        (p.get("name")?.as_str()? == pkg)
            .then(|| p.get("version")?.as_str().map(str::to_string))
            .flatten()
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
    fn a_pnpm_lockfile_that_also_locks_pnpm_is_read_past_its_first_document() {
        // What pnpm 12 writes when package.json has a `packageManager` field.
        let root = tree(
            "pnpm-documents",
            &[
                ("node_modules/.bin/tsc", ""),
                ("node_modules/typescript/package.json", r#"{"version": "7.1.2"}"#),
                ("node_modules/.bin/eslint", ""),
                ("node_modules/eslint/package.json", r#"{"version": "10.15.0"}"#),
                (
                    "pnpm-lock.yaml",
                    "---\nlockfileVersion: '9.0'\nimporters:\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.31.0\n        version: 12.31.0\n---\nlockfileVersion: '9.0'\nimporters:\n  .:\n    devDependencies:\n      eslint:\n        specifier: ^10\n        version: 10.14.0(jiti@2.7.0)\n      typescript:\n        specifier: 7.1.2\n        version: 7.1.2\n",
                ),
            ],
        );
        assert_eq!(node(&root, &root, "tsc", "typescript").unwrap().version, "7.1.2");
        assert_eq!(npm_lock_version(&root, &root, "typescript").as_deref(), Some("7.1.2"));
        let err = node(&root, &root, "eslint", "eslint").unwrap_err().to_string();
        assert!(
            err.contains("eslint 10.15.0 is installed but pnpm-lock.yaml locks 10.14.0"),
            "{err}"
        );
    }

    #[test]
    fn a_pnpm_shim_without_its_package_defers_to_the_install_above() {
        let root = tree(
            "pnpm-shim",
            &[
                // pnpm writes the shim in the package, but installs typescript only at the root.
                ("apps/server/node_modules/.bin/tsc", ""),
                ("node_modules/.bin/tsc", ""),
                ("node_modules/typescript/package.json", r#"{"version": "6.0.3"}"#),
                (
                    "pnpm-lock.yaml",
                    "lockfileVersion: '9.0'\nimporters:\n  .:\n    devDependencies:\n      typescript:\n        specifier: ~6.0.3\n        version: 6.0.3\n",
                ),
            ],
        );
        let found = node(&root, &root.join("apps/server"), "tsc", "typescript").unwrap();
        assert_eq!(found.version, "6.0.3");
        assert!(
            found.program.starts_with(root.join("node_modules")),
            "{}",
            found.program.display()
        );
    }

    #[test]
    fn lockfiles_name_the_version_a_repository_installs() {
        let root = tree(
            "locks",
            &[
                ("package.json", "{}"),
                (
                    "package-lock.json",
                    r#"{"packages": {"node_modules/@biomejs/biome": {"version": "2.5.15"}}}"#,
                ),
                ("svc/pyproject.toml", ""),
                (
                    "svc/uv.lock",
                    "version = 1\n[[package]]\nname = \"ruff\"\nversion = \"0.9.1\"\n",
                ),
            ],
        );
        assert_eq!(
            npm_lock_version(&root, &root, "@biomejs/biome").as_deref(),
            Some("2.5.15")
        );
        assert_eq!(npm_lock_version(&root, &root, "eslint"), None);
        assert_eq!(
            uv_lock_version(&root, &root.join("svc"), "ruff").as_deref(),
            Some("0.9.1")
        );
        assert_eq!(uv_lock_version(&root, &root.join("svc"), "ty"), None);
    }

    #[test]
    fn a_poetry_lock_records_versions_too() {
        let dir = std::env::temp_dir().join(format!("tangle-poetry-lock-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("svc")).unwrap();
        std::fs::write(
            dir.join("poetry.lock"),
            "[[package]]\nname = \"ruff\"\nversion = \"0.9.1\"\n",
        )
        .unwrap();
        assert_eq!(
            uv_lock_version(&dir, &dir.join("svc"), "ruff").as_deref(),
            Some("0.9.1")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
