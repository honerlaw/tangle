//! The Prettier a repository asks for: its major version decides its defaults.

use super::ctx::Repo;
use super::load;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The newest there is, which a range without an end installs.
pub const NEWEST: u64 = 3;

/// The manifest nearest the root that depends on Prettier, and the major version it asks for.
pub fn dependency(repo: &Repo<'_>) -> Option<(PathBuf, u64)> {
    let named = |f: &&&Path| {
        f.file_name()
            .is_some_and(|n| n == "package.json" || n == "package.yaml")
    };
    let mut manifests: Vec<&&Path> = repo.files.iter().filter(named).collect();
    manifests.sort_by_key(|f| f.components().count());
    manifests.into_iter().find_map(|rel| {
        let doc = load::file(repo.root, rel).ok()?;
        let wanted = ["dependencies", "devDependencies"]
            .iter()
            .find_map(|s| doc[*s]["prettier"].as_str())?;
        let range = cataloged(repo, wanted).unwrap_or_else(|| wanted.to_string());
        Some((rel.to_path_buf(), major(&range)))
    })
}

/// What pnpm's `catalog:` stands for.
fn cataloged(repo: &Repo<'_>, wanted: &str) -> Option<String> {
    let name = wanted.strip_prefix("catalog:")?;
    let doc = load::file(repo.root, Path::new("pnpm-workspace.yaml")).ok()?;
    let named: &Value = &doc["catalogs"][if name.is_empty() { "default" } else { name }]["prettier"];
    let default = &doc["catalog"]["prettier"];
    let found = named
        .as_str()
        .or_else(|| default.as_str().filter(|_| ["", "default"].contains(&name)));
    found.map(str::to_string)
}

/// The highest major version a range allows.
fn major(range: &str) -> u64 {
    let range = range.rsplit_once('@').map_or(range, |(_, r)| r);
    range.split("||").map(highest).max().unwrap_or(NEWEST)
}

fn highest(range: &str) -> u64 {
    let first = |s: &str| -> Option<u64> {
        s.trim_start_matches(['=', 'v', '^', '~', ' '])
            .split('.')
            .next()?
            .parse()
            .ok()
    };
    if let Some((_, below)) = range.rsplit_once('<') {
        let whole = below
            .trim_start_matches(['=', ' '])
            .split('.')
            .skip(1)
            .all(|n| n.trim() == "0");
        let excluded = u64::from(whole && !below.starts_with('='));
        return first(below).map_or(NEWEST, |n| n.saturating_sub(excluded));
    }
    if range.contains('>') {
        return NEWEST;
    }
    let last = range.rsplit(" - ").next().unwrap_or(range);
    first(last.split_whitespace().next().unwrap_or_default()).unwrap_or(NEWEST)
}

#[cfg(test)]
mod tests {
    use super::major;

    #[test]
    fn the_highest_major_a_range_allows() {
        let of = |ranges: &[&str]| -> Vec<u64> { ranges.iter().map(|r| major(r)).collect() };
        assert_eq!(of(&["~1.19.0", "1.x", "<2", ">=1.0.0 <2.0.0"]), [1; 4]);
        assert_eq!(
            of(&["^2.8", "^1.19 || ^2.0", "1 - 2", ">=1 <2.5", "<=2", "npm:prettier@^2"]),
            [2; 6]
        );
        assert_eq!(
            of(&["3.6.2", ">=1.0.0", "*", "latest", "^1 || ^2 || ^3", "catalog:"]),
            [3; 6]
        );
    }
}
