//! Permanent exemptions: findings accepted for good, each with a reason that cites a record.
//!
//! Two forms, held to one standard:
//!
//! - inline, in a comment on the finding's line or the line above it:
//!   `// tangle: allow <rule>[, <rule>] permanent: <reason> (<record>)`, or anywhere in the
//!   file as `tangle: allow-file …` for every finding of those rules in the file (file-level
//!   rules such as `one-export` point at a line the comment cannot sit above);
//! - `[[exemptions]]` in `tangle.toml`: `{ rule, path, reason }`, for every finding of `rule`
//!   in the files `path` matches.
//!
//! A reason has at least three words, is not a placeholder, and names at least one existing
//! file or directory under a `records` prefix (default `.minerva/`). An exemption that falls
//! short is a `suppression-uncited` finding and exempts nothing; one that exempts nothing is a
//! `suppression-unused` finding, so a stale exemption cannot hide the next violation.

use crate::finding::{Finding, RuleInfo, fingerprint};
use crate::model::{Severity, Site, Span};
use crate::project::{Project, build_globset};
use anyhow::Result;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const UNCITED: RuleInfo = RuleInfo {
    id: "suppression-uncited",
    summary: "An exemption without `permanent:`, a reason of three or more words, or an existing record it cites",
    default_severity: Severity::Error,
    options: &[],
};

pub const UNUSED: RuleInfo = RuleInfo {
    id: "suppression-unused",
    summary: "An exemption that exempts no finding",
    default_severity: Severity::Error,
    options: &[],
};

const MARKER: &[u8] = b"tangle: allow";
/// Files larger than this are not searched for inline exemptions (generated or vendored).
const MAX_SCANNED_BYTES: u64 = 2 * 1024 * 1024;
const MIN_REASON_WORDS: usize = 3;
const PLACEHOLDERS: &[&str] = &[
    "n/a",
    "na",
    "none",
    "todo",
    "tbd",
    "fixme",
    "xxx",
    "later",
    "temp",
    "temporary",
    "wip",
    "reason",
    "because",
    "-",
    "?",
];
/// What may sit between a comment opener and the marker: `//`, `#`, `/*`, `*`, `<!--`, `--`, `;`.
const COMMENT_OPENERS: &[&str] = &["//", "#", "/*", "*", "<!--", "--", ";"];
/// Extensions read as Markdown, where only `<!--` opens a comment.
const MARKDOWN: &[&str] = &["md", "mdx", "markdown"];

/// One inline `tangle: allow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// `allow-file`: every finding of the rules in this file, not just the next line's.
    pub whole_file: bool,
    pub rules: Vec<String>,
    /// The text after `permanent:`, or `None` when the directive does not say it.
    pub reason: Option<String>,
}

/// The result of applying permanent exemptions.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Findings no exemption accepts.
    pub kept: Vec<Finding>,
    /// How many findings were exempted.
    pub exempted: usize,
    /// `suppression-uncited` and `suppression-unused` findings.
    pub problems: Vec<Finding>,
}

struct Inline {
    file: PathBuf,
    line: u32,
    directive: Directive,
}

/// Accept the findings permanent exemptions cover. `known` says whether a rule id exists; `ran` says
/// whether a rule ran this time (an exemption for a rule that did not run is not judged), and
/// `complete` whether it checked everything (else an exemption is never unused).
pub fn apply(
    project: &Project,
    findings: Vec<Finding>,
    known: &dyn Fn(&str) -> bool,
    ran: &dyn Fn(&str) -> bool,
    complete: &dyn Fn(&str) -> bool,
) -> Result<Outcome> {
    let records = project.config.record_prefixes();
    let mut out = Outcome::default();

    // Config exemptions: validated up front, an unknown rule is a config error.
    let config_file = project
        .config_file()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| "tangle.toml".into());
    let config_text = std::fs::read_to_string(project.root().join(&config_file)).unwrap_or_default();
    struct ConfigEntry {
        rule: String,
        path: String,
        matcher: globset::GlobSet,
        valid: bool,
        site: Site,
        used: bool,
    }
    let mut entries = Vec::new();
    for e in &project.config.exemptions {
        if !known(&e.rule) {
            anyhow::bail!("[[exemptions]] names unknown rule `{}` (path {:?})", e.rule, e.path);
        }
        let site = Site {
            file: config_file.clone(),
            span: line_span(line_of(&config_text, &e.path)),
        };
        let problem = reason_problem(Some(&e.reason), project.root(), &records);
        if let Some(why) = problem.as_ref().filter(|_| ran(&e.rule)) {
            out.problems.push(problem_finding(
                &UNCITED,
                &site,
                format!("the exemption of `{}` for {} {why}", e.rule, e.path),
                &format!("config:{}:{}", e.rule, e.path),
            ));
        }
        entries.push(ConfigEntry {
            rule: e.rule.clone(),
            path: e.path.clone(),
            matcher: build_globset(std::slice::from_ref(&e.path))?,
            valid: problem.is_none(),
            site,
            used: false,
        });
    }

    let inline = scan_inline(project);
    let mut inline_used = vec![false; inline.len()];
    let mut inline_valid = Vec::with_capacity(inline.len());
    for d in &inline {
        let site = Site {
            file: d.file.clone(),
            span: line_span(d.line),
        };
        let fp = format!("inline:{}:{}", d.file.display(), d.directive.rules.join(","));
        let problem = inline_problem(&d.directive, known, project.root(), &records);
        let unknown = d.directive.rules.iter().any(|r| !known(r));
        // Judged when one of its rules ran, or when it names no known rule at all.
        let judged = d.directive.rules.is_empty() || unknown || d.directive.rules.iter().any(|r| ran(r));
        if let Some(why) = problem.as_ref().filter(|_| judged) {
            out.problems.push(problem_finding(
                &UNCITED,
                &site,
                format!("this `tangle: allow` {why}"),
                &fp,
            ));
        }
        inline_valid.push(problem.is_none());
    }

    // Each file's directives, so a finding is matched against its own file's only.
    let by_file = index_by_file(&inline);
    for f in findings {
        let by_inline = inline_match(&by_file, &inline, &inline_valid, &f);
        if let Some(i) = by_inline {
            inline_used[i] = true;
            out.exempted += 1;
            continue;
        }
        let by_config = entries
            .iter()
            .position(|e| e.valid && e.rule == f.rule_id && e.matcher.is_match(&f.location.file));
        if let Some(i) = by_config {
            entries[i].used = true;
            out.exempted += 1;
            continue;
        }
        out.kept.push(f);
    }

    for e in entries.iter().filter(|e| e.valid && !e.used && complete(&e.rule)) {
        out.problems.push(problem_finding(
            &UNUSED,
            &e.site,
            format!(
                "the exemption of `{}` for {} exempts no finding: remove it",
                e.rule, e.path
            ),
            &format!("config:{}:{}", e.rule, e.path),
        ));
    }
    for (i, d) in inline.iter().enumerate() {
        if inline_valid[i] && !inline_used[i] && d.directive.rules.iter().all(|r| complete(r)) {
            out.problems.push(problem_finding(
                &UNUSED,
                &Site {
                    file: d.file.clone(),
                    span: line_span(d.line),
                },
                format!(
                    "this `tangle: allow{} {}` exempts no finding {}: remove it",
                    if d.directive.whole_file { "-file" } else { "" },
                    d.directive.rules.join(", "),
                    if d.directive.whole_file {
                        "in this file"
                    } else {
                        "on its line or the next"
                    }
                ),
                &format!("inline:{}:{}", d.file.display(), d.directive.rules.join(",")),
            ));
        }
    }
    Ok(out)
}

/// Each file's inline directives, by index.
fn index_by_file(inline: &[Inline]) -> std::collections::HashMap<&Path, Vec<usize>> {
    let mut by_file: std::collections::HashMap<&Path, Vec<usize>> = std::collections::HashMap::new();
    for (i, d) in inline.iter().enumerate() {
        by_file.entry(d.file.as_path()).or_default().push(i);
    }
    by_file
}

/// The first valid inline directive that exempts `f`: in its file, on its line or the one
/// before (or file-wide), naming its rule.
fn inline_match(
    by_file: &std::collections::HashMap<&Path, Vec<usize>>,
    inline: &[Inline],
    valid: &[bool],
    f: &Finding,
) -> Option<usize> {
    let line = f.location.span.start_line;
    by_file.get(f.location.file.as_path())?.iter().copied().find(|&i| {
        let d = &inline[i];
        valid[i]
            && (d.directive.whole_file || d.line == line || d.line + 1 == line)
            && d.directive.rules.contains(&f.rule_id)
    })
}

/// Why an inline directive exempts nothing: it names no rule, an unknown rule, or no cited reason.
fn inline_problem(d: &Directive, known: &dyn Fn(&str) -> bool, root: &Path, records: &[String]) -> Option<String> {
    let unknown: Vec<&str> = d.rules.iter().map(String::as_str).filter(|r| !known(r)).collect();
    if d.rules.is_empty() {
        Some("names no rule: write `tangle: allow <rule> permanent: <reason> (<record>)`".to_string())
    } else if !unknown.is_empty() {
        Some(format!("names unknown rule `{}`", unknown.join("`, `")))
    } else {
        reason_problem(d.reason.as_deref(), root, records)
    }
}

/// The files a valid exemption takes out of some rules wholesale, for a writer that must leave
/// them alone (`tangle format`): a cited `[[exemptions]]` glob for the rule, or a cited inline
/// `tangle: allow` / `allow-file` naming it anywhere in the file. A line-scoped directive takes
/// the whole file, since a writer cannot change only the lines around it.
#[derive(Debug, Default)]
pub struct FileExemptions {
    globs: Vec<(String, globset::GlobSet)>,
    inline: BTreeSet<(PathBuf, String)>,
}

impl FileExemptions {
    /// Whether a valid exemption of `rule` covers `file` (project-relative).
    #[must_use]
    pub fn covers(&self, rule: &str, file: &Path) -> bool {
        self.globs.iter().any(|(r, g)| r == rule && g.is_match(file))
            || self.inline.contains(&(file.to_path_buf(), rule.to_string()))
    }
}

/// The valid exemptions of `rules`, as [`FileExemptions`], judged as [`apply`] judges them:
/// `known` says whether a rule id exists.
///
/// # Errors
///
/// When an `[[exemptions]]` entry names an unknown rule (as `tangle check` errors), or its path is
/// not a valid glob.
pub fn file_exemptions(project: &Project, rules: &[&str], known: &dyn Fn(&str) -> bool) -> Result<FileExemptions> {
    let records = project.config.record_prefixes();
    let mut out = FileExemptions::default();
    for e in &project.config.exemptions {
        if !known(&e.rule) {
            anyhow::bail!("[[exemptions]] names unknown rule `{}` (path {:?})", e.rule, e.path);
        }
        if rules.contains(&e.rule.as_str()) && reason_problem(Some(&e.reason), project.root(), &records).is_none() {
            out.globs
                .push((e.rule.clone(), build_globset(std::slice::from_ref(&e.path))?));
        }
    }
    for d in scan_inline(project) {
        if inline_problem(&d.directive, known, project.root(), &records).is_some() {
            continue;
        }
        for rule in d.directive.rules.iter().filter(|r| rules.contains(&r.as_str())) {
            out.inline.insert((d.file.clone(), rule.clone()));
        }
    }
    Ok(out)
}

/// Every inline directive in the project's files, in file then line order.
fn scan_inline(project: &Project) -> Vec<Inline> {
    let finder = memchr::memmem::Finder::new(MARKER);
    let mut found: Vec<Inline> = project
        .files()
        .par_iter()
        .flat_map_iter(|rel| {
            let path = project.root().join(rel);
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_SCANNED_BYTES);
            let bytes = if small {
                std::fs::read(&path).unwrap_or_default()
            } else {
                Vec::new()
            };
            let mut here = Vec::new();
            if finder.find(&bytes).is_none() {
                return here;
            }
            let text = String::from_utf8_lossy(&bytes);
            let markdown = rel
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| MARKDOWN.contains(&e));
            for (i, line) in text.lines().enumerate() {
                // In Markdown only an HTML comment is a comment: a fenced code example that
                // shows the syntax is documentation.
                let parsed = if markdown {
                    parse_directive_after(line, &["<!--"])
                } else {
                    parse_directive(line)
                };
                if let Some(directive) = parsed {
                    here.push(Inline {
                        file: rel.clone(),
                        line: i as u32 + 1,
                        directive,
                    });
                }
            }
            here
        })
        .collect();
    found.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    found
}

/// Parse a `tangle: allow` directive from one line of a comment. The marker must directly
/// follow a comment opener (`//`, `#`, `/*`, `*`, `<!--`, `--`, `;`) outside any string or
/// code span, so prose and string literals that mention the syntax are not directives.
pub fn parse_directive(line: &str) -> Option<Directive> {
    parse_directive_after(line, COMMENT_OPENERS)
}

/// [`parse_directive`] with the comment openers a file type allows.
fn parse_directive_after(line: &str, openers: &[&str]) -> Option<Directive> {
    let marker = std::str::from_utf8(MARKER).expect("ascii marker");
    let at = line.find(marker)?;
    let before = line[..at].trim();
    if !openers.iter().any(|o| before.ends_with(o)) {
        return None;
    }
    // Inside a string literal or a code span (an odd number of quotes or backticks before
    // it), the marker is text, not a directive.
    if unescaped(before, '"') % 2 == 1 || unescaped(before, '`') % 2 == 1 {
        return None;
    }
    let mut rest = &line[at + marker.len()..];
    let whole_file = match rest.strip_prefix("-file") {
        Some(r) => {
            rest = r;
            true
        }
        None => false,
    };
    if !rest.starts_with(char::is_whitespace) && !rest.is_empty() {
        return None;
    }
    let mut rest = rest.trim();
    for closer in ["*/", "-->"] {
        rest = rest.strip_suffix(closer).unwrap_or(rest).trim_end();
    }
    let (rules_text, reason) = match rest.find("permanent:") {
        Some(p) => (&rest[..p], Some(rest[p + "permanent:".len()..].trim().to_string())),
        None => (rest, None),
    };
    let rules: Vec<String> = rules_text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .collect();
    // Without `permanent:`, only the leading rule id is a rule; the rest is a reason that was
    // never introduced.
    let rules = if reason.is_none() {
        rules.into_iter().take(1).collect()
    } else {
        rules
    };
    Some(Directive {
        whole_file,
        rules,
        reason,
    })
}

/// How many times `quote` appears in `text` without a backslash before it.
fn unescaped(text: &str, quote: char) -> usize {
    let mut n = 0;
    let mut escaped = false;
    for c in text.chars() {
        if c == quote && !escaped {
            n += 1;
        }
        escaped = c == '\\' && !escaped;
    }
    n
}

/// Why a reason does not qualify, or `None` when it does.
pub fn reason_problem(reason: Option<&str>, root: &Path, records: &[String]) -> Option<String> {
    let Some(reason) = reason else {
        return Some("does not say `permanent:` with a reason citing a record".into());
    };
    let cited = cited_records(reason, records);
    let mut prose = reason.to_string();
    for r in &cited {
        prose = prose.replace(r.as_str(), " ");
    }
    let words: Vec<&str> = prose
        .split(|c: char| c.is_whitespace() || "()[],;:".contains(c))
        .filter(|w| w.chars().any(char::is_alphabetic))
        .collect();
    let lowered = prose
        .trim()
        .trim_matches(|c: char| "().,;: ".contains(c))
        .to_lowercase();
    if PLACEHOLDERS.contains(&lowered.as_str()) || words.len() < MIN_REASON_WORDS {
        return Some(format!(
            "needs a reason of at least {MIN_REASON_WORDS} words that is not a placeholder"
        ));
    }
    if cited.is_empty() {
        return Some(format!(
            "cites no record: name a file or directory under {}",
            records.join(" or ")
        ));
    }
    let missing: Vec<&String> = cited.iter().filter(|r| !root.join(r.as_str()).exists()).collect();
    if missing.len() == cited.len() {
        return Some(format!(
            "cites {} which does not exist",
            missing.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
    None
}

/// Every record path a reason names: a run of path characters starting with a record prefix.
fn cited_records(reason: &str, records: &[String]) -> Vec<String> {
    let mut out = BTreeSet::new();
    for prefix in records {
        let mut from = 0;
        while let Some(i) = reason[from..].find(prefix.as_str()) {
            let start = from + i;
            let starts_word = start == 0 || !is_path_char(reason[..start].chars().next_back().unwrap_or(' '));
            let len = reason[start..]
                .find(|c: char| !is_path_char(c))
                .unwrap_or(reason.len() - start);
            let path = reason[start..start + len].trim_end_matches(['.', ',']);
            if starts_word && path.len() > prefix.len() {
                out.insert(path.to_string());
            }
            from = start + len.max(1);
        }
    }
    out.into_iter().collect()
}

fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || "._/-#".contains(c)
}

fn line_of(text: &str, needle: &str) -> u32 {
    let quoted = format!("{needle:?}");
    text.lines()
        .position(|l| l.contains(&quoted))
        .map(|i| i as u32 + 1)
        .unwrap_or(1)
}

fn line_span(line: u32) -> Span {
    Span {
        start_line: line,
        start_column: 1,
        end_line: line,
        end_column: 1,
    }
}

/// A `suppression-uncited` finding: `key` is its identity for the baseline (a stable string,
/// never a line number).
pub fn uncited(site: &Site, message: String, key: &str) -> Finding {
    problem_finding(&UNCITED, site, message, key)
}

fn problem_finding(info: &RuleInfo, site: &Site, message: String, key: &str) -> Finding {
    Finding {
        rule_id: info.id.to_string(),
        severity: info.default_severity,
        message,
        location: site.clone(),
        related: Vec::new(),
        fingerprint: fingerprint(info.id, &[key.to_string()]),
        metric: None,
        members: Vec::new(),
        quantity: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> Vec<String> {
        vec![".minerva/".into()]
    }

    #[test]
    fn directives_are_comments_only() {
        let d = parse_directive("x = 1  # tangle: allow file-length permanent: a b c (.minerva/k.md)").unwrap();
        assert_eq!(d.rules, ["file-length"]);
        assert_eq!(d.reason.as_deref(), Some("a b c (.minerva/k.md)"));
        let d = parse_directive("/* tangle: allow one-export, file-length permanent: why it is so */").unwrap();
        assert_eq!(d.rules, ["one-export", "file-length"]);
        assert_eq!(d.reason.as_deref(), Some("why it is so"));
        assert_eq!(
            parse_directive("// tangle: allow banned-edges because").unwrap(),
            Directive {
                whole_file: false,
                rules: vec!["banned-edges".into()],
                reason: None
            }
        );
        let d = parse_directive("# tangle: allow-file one-export permanent: a b c").unwrap();
        assert!(d.whole_file && d.rules == ["one-export"]);
        assert_eq!(parse_directive("# tangle: allowed here"), None);
        // Prose and code that mention the syntax are not directives.
        assert_eq!(parse_directive("Write `tangle: allow <rule>` in a comment."), None);
        assert_eq!(parse_directive("let s = \"tangle: allow x\";"), None);
        assert_eq!(parse_directive("let s = \"# tangle: allow x\";"), None);
        assert_eq!(parse_directive("//!   `// tangle: allow <rule>`"), None);
        assert!(parse_directive("x = \"a\"  # tangle: allow file-length permanent: a b c").is_some());
        // Markdown: an HTML comment is a directive, a code example is not.
        assert!(parse_directive_after("<!-- tangle: allow x permanent: a b c -->", &["<!--"]).is_some());
        assert_eq!(
            parse_directive_after("// tangle: allow x permanent: a b c", &["<!--"]),
            None
        );
    }

    #[test]
    fn reasons_need_words_and_an_existing_record() {
        let root = std::env::temp_dir().join(format!("tangle-exempt-{}", std::process::id()));
        std::fs::create_dir_all(root.join(".minerva/knowledge")).unwrap();
        std::fs::write(root.join(".minerva/knowledge/k.md"), "").unwrap();
        let ok = |r: &str| reason_problem(Some(r), &root, &records());
        assert_eq!(ok("the schema mirror must match (.minerva/knowledge/k.md)"), None);
        assert_eq!(ok("see .minerva/knowledge/k.md, the schema mirror"), None);
        assert!(ok("todo (.minerva/knowledge/k.md)").unwrap().contains("3 words"));
        assert!(ok("too short here").unwrap().contains("cites no record"));
        assert!(
            ok("a long enough reason (.minerva/knowledge/gone.md)")
                .unwrap()
                .contains("does not exist")
        );
        assert!(reason_problem(None, &root, &records()).unwrap().contains("permanent:"));
        // A prefix inside another word is not a citation.
        assert!(
            ok("a long enough reason x.minerva/knowledge/k.md")
                .unwrap()
                .contains("cites no record")
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
