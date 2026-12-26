//! The Prettier a repository asks for: its major version decides its defaults.

use super::ctx::Repo;
use super::load;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The newest there is, which a range without an end installs.
pub const NEWEST: Version = (3, u64::MAX);

/// A major version and a minor one.
pub type Version = (u64, u64);

/// The manifest nearest the root that depends on Prettier, and the newest version it takes.
pub fn dependency(repo: &Repo<'_>) -> Option<(PathBuf, Version)> {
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
        Some((rel.to_path_buf(), newest(&range)))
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

/// The highest version a range allows.
fn newest(range: &str) -> Version {
    // Yarn's `patch:prettier@npm%3A2.8.8#<the patch>`.
    let range = range.split('#').next().unwrap_or_default().replace("%3A", ":");
    let range = range.rsplit_once('@').map_or(range.as_str(), |(_, r)| r);
    let range = range.trim_start_matches("workspace:").trim_start_matches("npm:");
    range.split("||").map(highest).max().unwrap_or(NEWEST)
}

fn highest(range: &str) -> Version {
    if let Some((_, below)) = range.rsplit_once('<') {
        return numbers(below).map_or(NEWEST, |n| last_below(&n, below.starts_with('=')));
    }
    if range.contains('>') {
        return NEWEST;
    }
    let last = range.rsplit(" - ").next().unwrap_or(range).trim();
    let one = last.split_whitespace().next().unwrap_or_default();
    numbers(one).map_or(NEWEST, |n| {
        let minor = n.get(1).copied().filter(|_| !one.starts_with('^'));
        (n[0], minor.unwrap_or(u64::MAX))
    })
}

/// The numbers a version starts with: `2.x` has one.
fn numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.trim_start_matches(['=', 'v', '^', '~', ' ']);
    let version = version.split([' ', '-']).next()?;
    let numbers: Vec<u64> = version.split('.').map_while(|n| n.parse().ok()).collect();
    (!numbers.is_empty()).then_some(numbers)
}

/// The last version before `n`, or `n` itself where the range `reaches` it.
fn last_below(n: &[u64], reaches: bool) -> Version {
    let at = |i: usize| n.get(i).copied().unwrap_or(0);
    match (at(0), at(1), at(2)) {
        (major, _, _) if reaches => (major, n.get(1).copied().unwrap_or(u64::MAX)),
        (major, 0, 0) => (major.saturating_sub(1), u64::MAX),
        (major, minor, 0) => (major, minor - 1),
        (major, minor, _) => (major, minor),
    }
}

#[cfg(test)]
mod tests {
    use super::newest;

    #[test]
    fn the_highest_major_a_range_allows() {
        let of = |ranges: &[&str]| -> Vec<u64> { ranges.iter().map(|r| newest(r).0).collect() };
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

    #[test]
    fn the_highest_minor_too() {
        for range in [
            "2.3.2",
            "~2.3.0",
            "2.3.x",
            "<2.4",
            "<=2.3",
            ">=2 <2.4.0",
            "1.19 || 2.3.1",
        ] {
            assert_eq!(newest(range), (2, 3), "{range}");
        }
        for range in ["2.4.0", "^2.3.0", "2", "2.x", "<3", "<=2"] {
            assert!(newest(range) >= (2, 4) && newest(range) < (3, 0), "{range}");
        }
    }
}
