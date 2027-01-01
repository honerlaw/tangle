//! Reading a `tsconfig.json`: as the JSON tsc takes, and which projects it references.

use crate::paths::{normalize, slash};
use std::path::Path;

static TRAILING_COMMA: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r",(\s*[}\]])").expect("regex"));

/// A tsconfig read as JSON with comments, trailing commas and a byte-order mark, as tsc reads it.
pub(crate) fn jsonc(text: &str) -> Option<serde_json::Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(&TRAILING_COMMA.replace_all(&strip_comments(text), "$1")).ok()
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// `text` without its `//` and `/* */` comments; strings are kept whole.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('"', _) => copy_string(&mut chars, &mut out),
            ('/', Some('/')) => while chars.next_if(|n| *n != '\n').is_some() {},
            ('/', Some('*')) => skip_block_comment(&mut chars),
            _ => out.push(c),
        }
    }
    out
}

/// Copy a string literal whose opening quote was just read, escapes and all.
fn copy_string(chars: &mut Chars<'_>, out: &mut String) {
    out.push('"');
    while let Some(c) = chars.next() {
        out.push(c);
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return,
            _ => {}
        }
    }
}

/// Skip a block comment whose `/` was just read.
fn skip_block_comment(chars: &mut Chars<'_>) {
    chars.next();
    let mut last = ' ';
    for n in chars.by_ref() {
        if last == '*' && n == '/' {
            return;
        }
        last = n;
    }
}

/// Whether a tsconfig checks nothing itself: `"files": []` and no `include`.
pub(crate) fn is_solution(config: &serde_json::Value) -> bool {
    config
        .get("files")
        .and_then(|v| v.as_array())
        .is_some_and(Vec::is_empty)
        && config.get("include").is_none()
}

/// Every project the tsconfig at `f` references, whether or not it exists.
pub(crate) fn reference_targets(f: &Path, config: &serde_json::Value) -> Vec<String> {
    let dir = f.parent().unwrap_or(Path::new(""));
    let paths = config
        .get("references")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten();
    paths
        .filter_map(|r| r.get("path")?.as_str())
        .map(|path| {
            let target = normalize(&dir.join(path));
            let target = if target.extension().is_some_and(|e| e == "json") {
                target
            } else {
                target.join("tsconfig.json")
            };
            slash(&target)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tsconfig_is_read_as_tsc_reads_it() {
        let v = jsonc("\u{feff}{\n  // \"files\": [],\n  \"include\": [\"https://x/*\"], /* c */\n}").unwrap();
        assert!(v.get("files").is_none());
        assert_eq!(v["include"][0], "https://x/*");
    }
}
