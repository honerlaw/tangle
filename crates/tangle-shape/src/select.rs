//! File selection shared by the shape rules: `paths` globs (a plain directory means everything
//! under it) minus `exclude` globs, each `paths` entry that is written required to match a file.

use anyhow::{Context, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};

/// A `paths`/`exclude` pair over the workspace's files.
pub struct FileSet {
    /// Who configured it, for errors: `[rules.file-length]`, `check \`x\``.
    owner: String,
    /// Empty when none are written: every file.
    paths: Vec<(String, GlobSet)>,
    exclude: GlobSet,
    /// Whether the repository wrote `exclude`, rather than a rule's default.
    excluded: bool,
}

impl FileSet {
    /// `owner` names where the globs are configured, for error messages. `*` matches across
    /// `/`, as everywhere else in the shape and graph rules.
    pub fn new(owner: &str, paths: &[String], exclude: &[String]) -> Result<Self> {
        Self::build(owner, paths, exclude, false)
    }

    /// Like [`FileSet::new`], but `*` and `?` stay within one path component, as in
    /// `.gitignore`: declarative checks name exact places (`migrations/*.sql`).
    pub fn per_component(owner: &str, paths: &[String], exclude: &[String]) -> Result<Self> {
        Self::build(owner, paths, exclude, true)
    }

    fn build(owner: &str, paths: &[String], exclude: &[String], literal_separator: bool) -> Result<Self> {
        let compiled = paths
            .iter()
            .map(|p| Ok((p.clone(), globs(owner, &expand(p), literal_separator)?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(FileSet {
            owner: owner.to_string(),
            paths: compiled,
            excluded: !exclude.is_empty(),
            exclude: globs(owner, exclude, literal_separator)?,
        })
    }

    /// The files of `[rules.<id>]`: `exclude` as the repository wrote it, else the rule's `default`.
    ///
    /// # Errors
    ///
    /// When a glob does not compile.
    pub fn for_rule(id: &str, paths: &[String], exclude: Option<&[String]>, default: &[String]) -> Result<Self> {
        let mut set = Self::new(&format!("[rules.{id}]"), paths, exclude.unwrap_or(default))?;
        set.excluded = exclude.is_some_and(|e| !e.is_empty());
        Ok(set)
    }

    pub fn matches(&self, rel: &Path) -> bool {
        !self.exclude.is_match(rel) && (self.paths.is_empty() || self.paths.iter().any(|(_, g)| g.is_match(rel)))
    }

    /// The selected files among `files`, failing when a written `paths` entry selects none (a
    /// moved directory would otherwise pass on what is left), or a written `exclude` leaves none
    /// (it would switch the rule off without a reason). A repository with nothing to check, or
    /// with nothing but what a default leaves out, is clean.
    pub fn select<'f>(&self, files: &'f [PathBuf], keep: impl Fn(&Path) -> bool) -> Result<Vec<&'f PathBuf>> {
        let picked: Vec<&PathBuf> = files.iter().filter(|f| keep(f) && self.matches(f)).collect();
        for (raw, g) in &self.paths {
            if !picked.iter().any(|f| g.is_match(f)) {
                anyhow::bail!("{} paths entry {raw:?} matches no file it checks", self.owner);
            }
        }
        if picked.is_empty() && self.excluded && files.iter().any(|f| keep(f)) {
            anyhow::bail!(
                "{} exclude leaves no file to check: switch the rule off with `severity = \"off\"` and a cited reason",
                self.owner
            );
        }
        Ok(picked)
    }
}

/// A plain directory (no glob characters) means the files under it; `.` is the whole project.
/// Paths are project-relative, so a leading `./` is dropped.
fn expand(p: &str) -> Vec<String> {
    let p = p.strip_prefix("./").unwrap_or(p);
    if p.is_empty() || p == "." {
        return vec!["**".to_string()];
    }
    if p.contains(['*', '?', '[', '{']) {
        vec![p.to_string()]
    } else {
        let d = p.trim_end_matches('/');
        vec![d.to_string(), format!("{d}/**")]
    }
}

fn globs(owner: &str, patterns: &[String], literal_separator: bool) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(
            GlobBuilder::new(p)
                .literal_separator(literal_separator)
                .build()
                .with_context(|| format!("invalid glob {p:?} in {owner}"))?,
        );
    }
    Ok(b.build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_mean_directories() {
        let set = FileSet::new("[rules.t]", &[".".into()], &[]).unwrap();
        assert!(set.matches(Path::new("a/b.ts")));
        let set = FileSet::new("[rules.t]", &["./src".into()], &[]).unwrap();
        assert!(set.matches(Path::new("src/a.ts")) && !set.matches(Path::new("srcx/a.ts")));
    }
}
