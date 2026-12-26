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
        let range = cataloged(repo, rel, wanted).unwrap_or_else(|| wanted.to_string());
        Some((rel.to_path_buf(), major(&range)))
    })
}

/// What `catalog:` stands for: pnpm, Yarn and Bun each keep theirs in a file at the workspace's root.
fn cataloged(repo: &Repo<'_>, manifest: &Path, wanted: &str) -> Option<String> {
    let name = wanted.strip_prefix("catalog:")?;
    let docs = manifest.ancestors().skip(1).flat_map(|dir| {
        let files = ["pnpm-workspace.yaml", ".yarnrc.yml", "package.json"];
        files.map(|f| load::file(repo.root, &dir.join(f)).unwrap_or_default())
    });
    let mut places = docs.flat_map(|doc| [doc["workspaces"].clone(), doc]);
    places.find_map(|at: Value| {
        let default = ["", "default"]
            .contains(&name)
            .then(|| at["catalog"]["prettier"].as_str());
        let named = at["catalogs"][if name.is_empty() { "default" } else { name }]["prettier"].as_str();
        named.or(default.flatten()).map(str::to_string)
    })
}

/// The highest major version a range allows.
fn major(range: &str) -> u64 {
    // Yarn's `patch:prettier@npm%3A2.8.8#<the patch>`.
    let range = range.split('#').next().unwrap_or_default().replace("%3A", ":");
    let range = range.rsplit_once('@').map_or(range.as_str(), |(_, r)| r);
    let range = range.trim_start_matches("workspace:").trim_start_matches("npm:");
    range.split("||").map(highest).max().unwrap_or(NEWEST)
}

fn highest(range: &str) -> u64 {
    let first = |s: &str| -> Option<u64> {
        let s = s.trim_start_matches(['=', 'v', '^', '~', ' ']);
        s.split('.').next()?.parse().ok()
    };
    if let Some((_, below)) = range.rsplit_once('<') {
        let reaches = below.starts_with('=');
        let below = below
            .trim_start_matches(['=', ' '])
            .split([' ', '-'])
            .next()
            .unwrap_or_default();
        let whole = below.split('.').skip(1).all(|n| ["0", "x", "*"].contains(&n));
        let excluded = u64::from(whole && !reaches);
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
            of(&[
                "^2.8",
                "^1.19 || ^2.0",
                "1 - 2",
                ">=1 <2.5",
                "<=2",
                "<3 >=2",
                "<3.x",
                ">=2.0.0 <3.0.0-0",
                "workspace:^2",
                "npm:^2.8.8",
                "patch:prettier@npm%3A2.8.8#~/a.patch",
                "npm:prettier@^2"
            ]),
            [2; 12]
        );
        assert_eq!(
            of(&["3.6.2", ">=1.0.0", "*", "latest", "^1 || ^2 || ^3", "catalog:"]),
            [3; 6]
        );
    }
}
