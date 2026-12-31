//! The rules of the pinned Ruff: its stable codes (the catalog's `ruff-rules.json`, generated from
//! the pinned release), the ones tangle leaves off, and what a selector selects among them.

use crate::import::renamed::successors;
use serde::Deserialize;
use std::sync::LazyLock;

/// Rules tangle leaves off, each with its kind.
pub const EXCLUDED: &[(&str, &str, &str)] = &[
    (
        "D203",
        "contradiction",
        "contradicts D211 (no blank line before a class docstring)",
    ),
    (
        "D213",
        "contradiction",
        "contradicts D212 (summary on the docstring's first line)",
    ),
    ("COM812", "formatter conflict", "`ruff format` decides trailing commas"),
    (
        "ISC001",
        "formatter conflict",
        "`ruff format` joins implicitly concatenated strings",
    ),
];

#[derive(Debug, Deserialize)]
struct Rules {
    version: String,
    codes: Vec<String>,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../catalog/ruff-rules.json")).expect("the compiled-in Ruff rules parse")
});

/// The pinned release's stable codes, less the rules tangle leaves off.
pub(crate) fn available() -> impl Iterator<Item = &'static str> {
    RULES
        .codes
        .iter()
        .map(String::as_str)
        .filter(|c| !EXCLUDED.iter().any(|(e, _, _)| e == c))
}

/// Whether Ruff's selector `entry` selects `code`: the same letters and a prefix of its digits
/// (`F` is not `FA`), except that `PL` is each of Pylint's four groups.
pub(crate) fn selects(entry: &str, code: &str) -> bool {
    let (group, digits) = split(entry);
    let (code_group, code_digits) = split(code);
    (group == code_group && code_digits.starts_with(digits)) || (entry == "PL" && code_group.starts_with("PL"))
}

/// A selector's letters and the rest.
pub(crate) fn split(code: &str) -> (&str, &str) {
    code.split_at(code.find(|c: char| !c.is_ascii_uppercase()).unwrap_or(code.len()))
}

/// The rules tangle can run that `selector` is an old name for.
pub(crate) fn renamed(selector: &str) -> Vec<&'static str> {
    let mut now = successors(|old| selects(selector, old));
    now.retain(|new| available().any(|c| c == *new));
    now
}

/// What an old name is called today: a code when it was one rule, or the groups.
pub(crate) fn names_now(selector: &str) -> String {
    let mut now = renamed(selector);
    if now.len() > 1 {
        now = now.into_iter().map(|c| split(c).0).collect();
        now.sort_unstable();
        now.dedup();
    }
    now.join("`, `")
}

/// Why `entry` selects nothing tangle can run.
pub(crate) fn refusal(entry: &str) -> String {
    if entry == "ALL" {
        return "`ALL` is what runs without it: leave `only` out".into();
    }
    if let Some((_, _, why)) = EXCLUDED.iter().find(|(c, _, _)| selects(entry, c)) {
        return format!("tangle leaves `{entry}` off: {why}");
    }
    let now = names_now(entry);
    if now.is_empty() {
        format!("`{entry}` names no stable rule of Ruff {}", RULES.version)
    } else {
        format!("`{entry}` is an old name: Ruff calls it `{now}` now")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    #[test]
    fn the_rules_are_the_pinned_releases() {
        assert_eq!(RULES.version, crate::catalog::catalog().tools["ruff"].version);
    }

    /// The rules the pinned Ruff enables for `select`, or none when it refuses it.
    fn enabled(ruff: &Path, dir: &Path, select: &str) -> BTreeSet<String> {
        let out = std::process::Command::new(ruff)
            .args([
                "check",
                "--isolated",
                "--no-cache",
                "--show-settings",
                "--select",
                select,
                "a.py",
            ])
            .current_dir(dir)
            .output()
            .unwrap();
        let settings = String::from_utf8_lossy(&out.stdout);
        let Some((_, rest)) = settings.split_once("linter.rules.enabled = [") else {
            return BTreeSet::new();
        };
        let list = rest.split(']').next().unwrap_or("");
        list.split(['(', ')']).skip(1).step_by(2).map(str::to_string).collect()
    }

    /// Every textual prefix of every stable code, and the old groups that are prefixes of none.
    #[test]
    fn the_pinned_ruff_selects_the_same_rules() {
        if std::env::var_os("TANGLE_FETCH_TESTS").is_none() {
            eprintln!("skipped: set TANGLE_FETCH_TESTS=1 to fetch Ruff and ask it");
            return;
        }
        let mut entries: BTreeSet<&str> = RULES
            .codes
            .iter()
            .flat_map(|c| (1..=c.len()).map(move |n| &c[..n]))
            .collect();
        entries.extend(["TCH", "TRIO", "TYP", "PDV", "R", "U", "IC"]);
        let excluded = |c: &str| EXCLUDED.iter().any(|(e, _, _)| *e == c);
        // Once: finding the program hashes it.
        let ruff = crate::catalog::ready("ruff").unwrap().program;
        // `--show-settings` wants a file.
        let dir = std::env::temp_dir().join(format!("tangle-ruff-selection-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.py"), "").unwrap();
        let next = std::sync::Mutex::new(entries.into_iter());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    loop {
                        let Some(entry) = next.lock().unwrap().next() else {
                            break;
                        };
                        let theirs: BTreeSet<String> = enabled(&ruff, &dir, entry)
                            .into_iter()
                            .filter(|c| !excluded(c))
                            .collect();
                        let ours: BTreeSet<String> =
                            available().filter(|c| selects(entry, c)).map(str::to_string).collect();
                        if ours.is_empty() && !theirs.is_empty() {
                            // An old name: the message names the groups Ruff takes it for.
                            let said = refusal(entry);
                            let groups: BTreeSet<&str> = theirs.iter().map(|c| split(c).0).collect();
                            assert!(said.contains("old name"), "{entry}: {said}");
                            // Between backticks: the entry, then each name.
                            let named: BTreeSet<&str> =
                                said.split('`').skip(3).step_by(2).map(|name| split(name).0).collect();
                            assert_eq!(named, groups, "{entry}: {said}");
                        } else {
                            assert_eq!(ours, theirs, "{entry}");
                        }
                    }
                });
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
