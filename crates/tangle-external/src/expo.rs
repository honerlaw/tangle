//! The `process.env` reads Expo replaces at build time, which Biome's `noProcessEnv` and
//! `noProcessGlobal` would otherwise reject in every Expo app.
//!
//! Expo inlines `process.env.EXPO_PUBLIC_<NAME>` written with dot notation, and nothing else:
//! a bracket read or a destructured name is left as it is, and Metro cannot bundle
//! `node:process`, so the rules' advice cannot be followed there. Neither rule takes an option,
//! so tangle drops their findings on exactly that expression, in a file whose nearest
//! `package.json` declares `expo`. Every other use of `process` is still reported. The synced
//! `biome.jsonc` cannot say this, so Biome in an editor still marks those reads.

use crate::tools::Raw;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The Biome rules that report a `process.env` read.
pub const RULES: [&str; 2] = ["lint/style/noProcessEnv", "lint/correctness/noProcessGlobal"];

/// What Expo replaces: `process.env.EXPO_PUBLIC_` and a name.
const PREFIX: &str = "process.env.EXPO_PUBLIC_";

/// The manifest sections that declare a dependency.
const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

/// Operators that write to what stands before them. Longer spellings come first.
const WRITES: &[&str] = &[
    ">>>=", "**=", "<<=", ">>=", "&&=", "||=", "??=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "++", "--",
];

/// Each package directory (project-relative) → whether its own `package.json` declares `expo`.
pub struct Packages(BTreeMap<PathBuf, bool>);

impl Packages {
    #[must_use]
    pub fn load(root: &Path, files: &[PathBuf]) -> Self {
        let declares = |f: &Path| {
            let text = std::fs::read_to_string(root.join(f)).ok()?;
            let json: Value = serde_json::from_str(&text).ok()?;
            Some(SECTIONS.iter().any(|s| json[s].get("expo").is_some()))
        };
        Packages(
            files
                .iter()
                .filter(|f| f.file_name().is_some_and(|n| n == "package.json"))
                .filter(|f| !f.components().any(|c| c.as_os_str() == "node_modules"))
                .map(|f| {
                    let dir = f.parent().map(Path::to_path_buf).unwrap_or_default();
                    (dir, declares(f).unwrap_or(false))
                })
                .collect(),
        )
    }

    /// Whether any package declares `expo`: if none does, nothing is dropped.
    #[must_use]
    pub fn any(&self) -> bool {
        self.0.values().any(|e| *e)
    }

    /// Whether `file`'s nearest `package.json` declares `expo`.
    fn expo(&self, file: &Path) -> bool {
        file.ancestors()
            .skip(1)
            .find_map(|d| self.0.get(d))
            .copied()
            .unwrap_or(false)
    }

    /// `raws` without the findings on a read Expo inlines.
    #[must_use]
    pub fn keep(&self, root: &Path, raws: Vec<Raw>) -> Vec<Raw> {
        let mut texts: HashMap<PathBuf, Option<String>> = HashMap::new();
        raws.into_iter()
            .filter(|r| {
                if !RULES.contains(&r.code.as_str()) || !self.expo(&r.file) {
                    return true;
                }
                let text = texts
                    .entry(r.file.clone())
                    .or_insert_with(|| std::fs::read_to_string(root.join(&r.file)).ok());
                // From the finding's line to the end: an assignment may follow on a later line.
                let from = text.as_deref().and_then(|t| {
                    let skip = r.line.saturating_sub(1) as usize;
                    let at: usize = t.split_inclusive('\n').take(skip).map(str::len).sum();
                    t.get(at..).filter(|rest| !rest.is_empty())
                });
                !from.is_some_and(|f| inlined(f, r.column))
            })
            .collect()
    }
}

/// Whether the expression at `column` (1-based, in characters, as Biome reports it) of the first
/// line of `text` (that line and the rest of the file) is a read Expo inlines:
/// `process.env.EXPO_PUBLIC_<NAME>`, whole, and not written to, on this line or a later one.
#[must_use]
pub fn inlined(text: &str, column: u32) -> bool {
    let line = text.lines().next().unwrap_or_default();
    let start = column.saturating_sub(1) as usize;
    let Some((at, _)) = line.char_indices().nth(start) else {
        return false;
    };
    let (before, rest) = text.split_at(at);
    let Some(after_prefix) = rest.strip_prefix(PREFIX) else {
        return false;
    };
    let name = after_prefix
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(after_prefix.len());
    let after = &after_prefix[name..];
    if name == 0 || after.starts_with(|c: char| c.is_alphanumeric() || c == '$' || c == '\\') {
        return false;
    }
    // `a.process.env.X` is some other object's `process`.
    let before = before.trim_end();
    if before.ends_with('.') {
        return false;
    }
    let deleted = before
        .strip_suffix("delete")
        .is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$'));
    if deleted || before.ends_with("++") || before.ends_with("--") {
        return false;
    }
    let after = after.trim_start();
    let assigned = after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=>");
    !(assigned || WRITES.iter().any(|w| after.starts_with(w)))
}

#[cfg(test)]
mod tests;
