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

use crate::selection::Selection;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;
use tangle_core::{Finding, Site, Span, exempt};

/// How one tool spells its directives.
pub struct Directives {
    /// The file extensions the tool reads.
    pub extensions: &'static [&'static str],
    /// Other files it reads, by name (`Dockerfile`, a script with a shebang-less name).
    pub also: fn(&Path) -> bool,
    /// The directive itself.
    pub pattern: &'static LazyLock<Regex>,
    /// Where on a line it counts.
    pub place: Place,
}

/// Where a directive counts, so one quoted in a string or a doc comment does not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// After a `//` or `/*` comment opener, or first on a line of its own, as inside a longer block
    /// comment (JavaScript-family tools).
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
static OXLINT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\boxlint-disable(?:-next-line|-line)?\b").expect("regex"));
static BIOME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bbiome-ignore(?:-all|-start)?\b").expect("regex"));
static TSC_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@ts-(?:expect-error|ignore|nocheck)\b").expect("regex"));
static RUFF_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*(?:(?:ruff|flake8):\s*)?noqa\b").expect("regex"));
/// The codes a `noqa` names, separated as Ruff reads them (it warns about joined ones and takes
/// them all the same).
static NOQA_CODES_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"noqa\s*:[\s,]*((?:[A-Z]+[0-9]+[\s,]*)+)").expect("regex"));
static CODE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z]+[0-9]+").expect("regex"));
static TY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*(?:ty|type):\s*ignore\b").expect("regex"));
static CLIPPY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#!?\[\s*(?:allow|expect)\s*\(").expect("regex"));
static RUSTFMT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#!?\[\s*rustfmt::skip").expect("regex"));

pub static ESLINT: Directives = Directives {
    extensions: JS,
    also: nothing,
    pattern: &ESLINT_RE,
    place: Place::Comment,
};
pub static OXLINT: Directives = Directives {
    extensions: JS,
    also: nothing,
    pattern: &OXLINT_RE,
    place: Place::Comment,
};
pub static BIOME: Directives = Directives {
    extensions: BIOME_FILES,
    also: nothing,
    pattern: &BIOME_RE,
    place: Place::Comment,
};
pub static TSC: Directives = Directives {
    extensions: TS,
    also: nothing,
    pattern: &TSC_RE,
    place: Place::Comment,
};
pub static RUFF: Directives = Directives {
    extensions: PY,
    also: nothing,
    pattern: &RUFF_RE,
    place: Place::Anywhere,
};
pub static TY: Directives = Directives {
    extensions: PY,
    also: nothing,
    pattern: &TY_RE,
    place: Place::Anywhere,
};
pub static CLIPPY: Directives = Directives {
    extensions: RS,
    also: nothing,
    pattern: &CLIPPY_RE,
    place: Place::LineStart,
};
pub static RUSTFMT: Directives = Directives {
    extensions: RS,
    also: nothing,
    pattern: &RUSTFMT_RE,
    place: Place::LineStart,
};

fn nothing(_: &Path) -> bool {
    false
}

fn any_file(_: &Path) -> bool {
    true
}

/// `Dockerfile`, `Dockerfile.api`, `api.Dockerfile`.
pub fn is_dockerfile(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // BuildKit reads `<Dockerfile>.dockerignore` beside each Dockerfile; the others are prose.
    if [".dockerignore", ".md", ".mdx", ".rst", ".adoc", ".txt"]
        .iter()
        .any(|e| name.ends_with(e))
    {
        return false;
    }
    // `DockerfileParser.java` is not one.
    let named = |rest: &str| !rest.starts_with(char::is_alphabetic);
    name.strip_prefix("Dockerfile").is_some_and(named) || name.ends_with(".Dockerfile") || name.ends_with(".dockerfile")
}

const SH: &[&str] = &["sh", "bash", "yml", "yaml"];
const TF: &[&str] = &["tf"];
const YAML: &[&str] = &["yml", "yaml"];
const CHECKOV_FILES: &[&str] = &["tf", "yml", "yaml", "json"];
const NONE: &[&str] = &[];

static SHELLCHECK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\s*shellcheck\s+(?:disable|source)=").expect("regex"));
static HADOLINT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\s*hadolint\s+(?:global\s+)?ignore=").expect("regex"));
static TFLINT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:#|//)\s*tflint-ignore(?:-file)?:").expect("regex"));
static CHECKOV_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"checkov:skip=|checkov\.io/skip\d").expect("regex"));
static KUBE_LINTER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"ignore-check\.kube-linter\.io/|kube-linter\.io/ignore-all").expect("regex"));
static ZIZMOR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*zizmor:\s*ignore\b").expect("regex"));
// Spelled with a class so this line is not itself a trufflehog directive.
static TRUFFLEHOG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"trufflehog[:]ignore\b").expect("regex"));
static SQUAWK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"--\s*squawk-(?:ignore(?:-file)?|disable-assume-in-transaction)\b").expect("regex"));
static NEVER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\s\S]").expect("regex"));

pub static SHELLCHECK: Directives = Directives {
    extensions: SH,
    also: nothing,
    pattern: &SHELLCHECK_RE,
    place: Place::Anywhere,
};
pub static HADOLINT: Directives = Directives {
    extensions: NONE,
    also: is_dockerfile,
    pattern: &HADOLINT_RE,
    place: Place::Anywhere,
};
pub static TFLINT: Directives = Directives {
    extensions: TF,
    also: nothing,
    pattern: &TFLINT_RE,
    place: Place::Anywhere,
};
pub static CHECKOV: Directives = Directives {
    extensions: CHECKOV_FILES,
    also: is_dockerfile,
    pattern: &CHECKOV_RE,
    place: Place::Anywhere,
};
pub static KUBE_LINTER: Directives = Directives {
    extensions: YAML,
    also: nothing,
    pattern: &KUBE_LINTER_RE,
    place: Place::Anywhere,
};
pub static ZIZMOR: Directives = Directives {
    extensions: YAML,
    also: nothing,
    pattern: &ZIZMOR_RE,
    place: Place::Anywhere,
};
pub static TRUFFLEHOG: Directives = Directives {
    extensions: NONE,
    also: any_file,
    pattern: &TRUFFLEHOG_RE,
    place: Place::Anywhere,
};
pub static SQUAWK: Directives = Directives {
    extensions: &["sql"],
    also: nothing,
    pattern: &SQUAWK_RE,
    place: Place::Anywhere,
};
/// A tool with no inline directive of its own (actionlint, kubeconform, osv-scanner).
pub static NO_DIRECTIVES: Directives = Directives {
    extensions: NONE,
    also: nothing,
    pattern: &NEVER_RE,
    place: Place::Anywhere,
};

impl Directives {
    pub fn reads(&self, rel: &Path) -> bool {
        rel.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| self.extensions.contains(&e))
            || (self.also)(rel)
    }

    /// The directive on `line`, if it is one: its text from the marker to the end of the line.
    pub fn find<'l>(&self, line: &'l str) -> Option<&'l str> {
        let m = self.pattern.find(line)?;
        let before = &line[..m.start()];
        let counts = match self.place {
            Place::Comment => {
                let start = before.trim_start();
                start.is_empty() || start.starts_with('*') || before.contains("//") || before.contains("/*")
            }
            Place::Anywhere => true,
            Place::LineStart => before.trim().is_empty(),
        };
        if !counts {
            return None;
        }
        Some(&line[m.start()..])
    }
}

/// Whether each `noqa` from the first on a line names codes and `only` runs none of them: they
/// suppress nothing yet, and are judged once one of the rules is on. One that names no code
/// suppresses every rule. Each counts, because the first may be text in a string.
fn dormant(directives: &str, only: &Selection) -> bool {
    RUFF_RE.find_iter(directives).all(|m| {
        NOQA_CODES_RE
            .captures(&directives[m.start()..])
            .is_some_and(|c| c.get(0).is_some_and(|all| all.start() < m.len()) && !names_one_on(&c[1], only))
    })
}

fn names_one_on(codes: &str, only: &Selection) -> bool {
    CODE_RE.find_iter(codes).any(|code| only.runs(code.as_str()))
}

/// `suppression-uncited` findings for every directive in `text` whose reason falls short. `only`
/// is the part of Ruff that runs, when the repository narrowed it.
pub fn uncited(
    tool: &str,
    directives: &Directives,
    rel: &Path,
    text: &str,
    root: &Path,
    records: &[String],
    only: Option<&Selection>,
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
        if only.is_some_and(|only| dormant(found, only)) {
            continue;
        }
        let rest = found
            .trim_end()
            .trim_end_matches("*/")
            .trim_end_matches("-->")
            .trim_end();
        let reason = rest.find("permanent:").map(|at| rest[at + "permanent:".len()..].trim());
        let Some(problem) = tangle_core::reason::problem(reason, root, records) else {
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
    fn a_directive_counts_wherever_a_comment_can_start_it() {
        for line in [
            "// oxlint-disable-next-line",
            "x(); /* oxlint-disable-line */",
            " * oxlint-disable",
            // Inside a block comment opened on an earlier line.
            "oxlint-disable",
            "   oxlint-disable typescript/no-floating-promises",
        ] {
            assert!(OXLINT.find(line).is_some(), "{line}");
        }
        assert!(OXLINT.find("const name = \"oxlint-disable\";").is_none());
    }

    #[test]
    fn a_noqa_that_names_only_rules_left_out_is_not_judged_yet() {
        let table = toml::from_str("only = [\"F\", \"TC\"]").unwrap();
        let only = Selection::read(&table).unwrap();
        let judged = |line: &str, only: Option<&Selection>| {
            !uncited("ruff", &RUFF, Path::new("a.py"), line, Path::new("/"), &[], only).is_empty()
        };
        for line in [
            "x = 1  # noqa: E501",
            "x = 1  # noqa:E501,D100 and F401 is not named here",
            "# ruff: noqa: E501, D100",
            "# flake8: noqa: E501",
            "x = 1  # noqa: WPS432",
        ] {
            assert!(!judged(line, only.as_ref()), "{line}");
            assert!(judged(line, None), "{line}");
        }
        for line in [
            "x = 1  # noqa",
            "# ruff: noqa",
            "x = 1  # noqa: F401",
            "x = 1  # noqa: E501, F401",
            "x = 1  # noqa: E501 F401",
            "x = 1  # noqa: E501F401",
            // Only the second is a comment.
            "print(\"# noqa: E501\"); import os  # noqa: F401",
            "print(\"# noqa: E501\"); import os  # noqa",
            "print(\"# noqa\"); import os  # noqa: E501",
            // TC001 by its old name.
            "x = 1  # noqa: TCH001",
        ] {
            assert!(judged(line, only.as_ref()), "{line}");
        }
    }

    #[test]
    fn directives_need_a_cited_reason() {
        let root = std::env::temp_dir().join(format!("tangle-directives-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".minerva/knowledge")).unwrap();
        std::fs::write(root.join(".minerva/knowledge/cli.md"), "").unwrap();
        let records = vec![".minerva/".to_string()];
        let ts = "// eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/cli.md)\nconsole.log(1);\n/* eslint-disable no-alert */\nconst s = 'eslint-disable is only text here';\n";
        let found = uncited("eslint", &ESLINT, Path::new("a.ts"), ts, &root, &records, None);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].location.span.start_line, 3);
        assert!(
            found[0].message.contains("does not say `permanent:`"),
            "{}",
            found[0].message
        );

        let py = "import os  # noqa: F401\nx = y  # type: ignore[name-defined]  permanent: generated stubs lack it (.minerva/knowledge/cli.md)\n";
        assert_eq!(
            uncited("ruff", &RUFF, Path::new("a.py"), py, &root, &records, None).len(),
            1
        );
        assert_eq!(
            uncited("ty", &TY, Path::new("a.py"), py, &root, &records, None).len(),
            0
        );

        let rs = "#[allow(dead_code)] // permanent: kept for the FFI table (.minerva/knowledge/cli.md)\nfn a() {}\n#![allow(clippy::all)]\n    #[rustfmt::skip]\n//! a doc that mentions #[allow(x)]\nlet s = \"#[rustfmt::skip]\";\n";
        assert_eq!(
            uncited("clippy", &CLIPPY, Path::new("a.rs"), rs, &root, &records, None).len(),
            1
        );
        assert_eq!(
            uncited("rustfmt", &RUSTFMT, Path::new("a.rs"), rs, &root, &records, None).len(),
            1
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
