//! What makes the reason of an exemption or a switch qualify: enough words, and a record that
//! exists.

use std::collections::BTreeSet;
use std::path::Path;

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

/// Why a reason does not qualify, or `None` when it does.
#[must_use]
pub fn problem(reason: Option<&str>, root: &Path, records: &[String]) -> Option<String> {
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
