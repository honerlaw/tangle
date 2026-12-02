//! A tool's own suppression directives (`eslint-disable`, `noqa`, `@ts-expect-error`,
//! `#[allow(...)]`, …) are permanent exemptions too, so they are held to the same rule as
//! `tangle: allow`: the rest of the line says `permanent:`, a reason of at least three words,
//! and an existing record it cites.
//!
//! ```ts
//! // eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/x.md)
//! ```
//!
//! A directive that falls short is a `suppression-uncited` finding. The tool still honours
//! it, so the finding is what keeps it visible: a repository adopting tangle holds the ones
//! it has in its baseline and cites or removes them over time.

use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;
use tangle_core::{Finding, Site, Span, exempt};

/// How one tool spells its directives.
pub struct Directives {
    /// The file extensions the tool reads.
    pub extensions: &'static [&'static str],
    /// The directive itself.
    pub pattern: &'static LazyLock<Regex>,
    /// Where on a line it counts.
    pub place: Place,
}

/// Where a directive counts, so one quoted in a string or a doc comment does not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// After a `//` or `/*` comment opener (JavaScript-family tools).
    Comment,
    /// Inside a `#` comment, which is where Python reads it.
    Anywhere,
    /// Where the line's code begins: a Rust attribute.
    LineStart,
}

const JS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];
const BIOME_FILES: &[&str] = &[
    "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "json", "jsonc", "css", "graphql",
];
const TS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx"];
const PY: &[&str] = &["py", "pyi"];
const RS: &[&str] = &["rs"];

static ESLINT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\beslint-disable(?:-next-line|-line)?\b").expect("regex"));
static BIOME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bbiome-ignore(?:-all|-start)?\b").expect("regex"));
static TSC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@ts-(?:expect-error|ignore|nocheck)\b").expect("regex"));
static RUFF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*(?:(?:ruff|flake8):\s*)?noqa\b").expect("regex"));
static TY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*(?:ty|type):\s*ignore\b").expect("regex"));
static CLIPPY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#!?\[\s*(?:allow|expect)\s*\(").expect("regex"));
static RUSTFMT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#!?\[\s*rustfmt::skip").expect("regex"));

pub static ESLINT: Directives = Directives {
    extensions: JS,
    pattern: &ESLINT_RE,
    place: Place::Comment,
};
pub static BIOME: Directives = Directives {
    extensions: BIOME_FILES,
    pattern: &BIOME_RE,
    place: Place::Comment,
};
pub static TSC: Directives = Directives {
    extensions: TS,
    pattern: &TSC_RE,
    place: Place::Comment,
};
pub static RUFF: Directives = Directives {
    extensions: PY,
    pattern: &RUFF_RE,
    place: Place::Anywhere,
};
pub static TY: Directives = Directives {
    extensions: PY,
    pattern: &TY_RE,
    place: Place::Anywhere,
};
pub static CLIPPY: Directives = Directives {
    extensions: RS,
    pattern: &CLIPPY_RE,
    place: Place::LineStart,
};
pub static RUSTFMT: Directives = Directives {
    extensions: RS,
    pattern: &RUSTFMT_RE,
    place: Place::LineStart,
};

impl Directives {
    pub fn reads(&self, rel: &Path) -> bool {
        rel.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| self.extensions.contains(&e))
    }

    /// The directive on `line`, if it is one: its text from the marker to the end of the line.
    pub fn find<'l>(&self, line: &'l str) -> Option<&'l str> {
        let m = self.pattern.find(line)?;
        let before = &line[..m.start()];
        let counts = match self.place {
            Place::Comment => before.contains("//") || before.contains("/*") || before.trim_start().starts_with('*'),
            Place::Anywhere => true,
            Place::LineStart => before.trim().is_empty(),
        };
        if !counts {
            return None;
        }
        Some(&line[m.start()..])
    }
}

/// `suppression-uncited` findings for every directive in `text` whose reason falls short.
pub fn uncited(
    tool: &str,
    directives: &Directives,
    rel: &Path,
    text: &str,
    root: &Path,
    records: &[String],
) -> Vec<Finding> {
    let mut out = Vec::new();
    // Cheap reject: most files hold no directive at all.
    if !directives.pattern.is_match(text) {
        return out;
    }
    for (i, line) in text.lines().enumerate() {
        let Some(found) = directives.find(line) else {
            continue;
        };
        let rest = found
            .trim_end()
            .trim_end_matches("*/")
            .trim_end_matches("-->")
            .trim_end();
        let reason = rest.find("permanent:").map(|at| rest[at + "permanent:".len()..].trim());
        let Some(problem) = exempt::reason_problem(reason, root, records) else {
            continue;
        };
        let shown: String = rest.chars().take(60).collect();
        let site = Site {
            file: rel.to_path_buf(),
            span: Span {
                start_line: i as u32 + 1,
                start_column: 1,
                end_line: i as u32 + 1,
                end_column: 1,
            },
        };
        let key = format!("{tool}:{}:{}", rel.to_string_lossy().replace('\\', "/"), rest.trim());
        out.push(exempt::uncited(
            &site,
            format!("this {tool} suppression `{shown}` {problem}"),
            &key,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives_need_a_cited_reason() {
        let root = std::env::temp_dir().join(format!("tangle-directives-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".minerva/knowledge")).unwrap();
        std::fs::write(root.join(".minerva/knowledge/cli.md"), "").unwrap();
        let records = vec![".minerva/".to_string()];
        let ts = "// eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/cli.md)\nconsole.log(1);\n/* eslint-disable no-alert */\nconst s = 'eslint-disable is only text here';\n";
        let found = uncited("eslint", &ESLINT, Path::new("a.ts"), ts, &root, &records);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].location.span.start_line, 3);
        assert!(
            found[0].message.contains("does not say `permanent:`"),
            "{}",
            found[0].message
        );

        let py = "import os  # noqa: F401\nx = y  # type: ignore[name-defined]  permanent: generated stubs lack it (.minerva/knowledge/cli.md)\n";
        assert_eq!(uncited("ruff", &RUFF, Path::new("a.py"), py, &root, &records).len(), 1);
        assert_eq!(uncited("ty", &TY, Path::new("a.py"), py, &root, &records).len(), 0);

        let rs = "#[allow(dead_code)] // permanent: kept for the FFI table (.minerva/knowledge/cli.md)\nfn a() {}\n#![allow(clippy::all)]\n    #[rustfmt::skip]\n//! a doc that mentions #[allow(x)]\nlet s = \"#[rustfmt::skip]\";\n";
        assert_eq!(
            uncited("clippy", &CLIPPY, Path::new("a.rs"), rs, &root, &records).len(),
            1
        );
        assert_eq!(
            uncited("rustfmt", &RUSTFMT, Path::new("a.rs"), rs, &root, &records).len(),
            1
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
