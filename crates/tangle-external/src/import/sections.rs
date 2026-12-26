//! The sections of an `.editorconfig`, and the files each one names.

use globset::{GlobBuilder, GlobMatcher};
use std::path::Path;

pub struct Section {
    pub name: String,
    pub pairs: Vec<(String, String)>,
    globs: Vec<GlobMatcher>,
}

impl Section {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            pairs: Vec::new(),
            globs: globs(name),
        }
    }

    /// Whether it names a file, given from the directory of the `.editorconfig`.
    pub fn names(&self, rel: &Path) -> bool {
        self.globs.iter().any(|g| g.is_match(rel))
    }
}

/// The sections as Prettier 3 and Biome read them: one line they cannot parse and they take
/// nothing from the file. A section named twice is one, where it was first.
pub fn strict(text: &str) -> Option<Vec<Section>> {
    let mut out: Vec<Section> = Vec::new();
    let mut at = None;
    for line in lines(text) {
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest.strip_suffix(']')?;
            at = out.iter().position(|s| s.name == name).or_else(|| {
                out.push(Section::new(name));
                Some(out.len() - 1)
            });
        } else {
            let (key, value) = line.split_once('=')?;
            if let Some(n) = at {
                out[n].pairs.push(pair(key, value));
            }
        }
    }
    Some(out)
}

/// The sections as Prettier 1 and 2 read them: a comment may end a line, `:` may stand for `=`,
/// and a line that is neither is passed over.
pub fn lenient(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in lines(text) {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push(Section::new(name));
        } else if let (Some((key, value)), Some(section)) = (line.split_once(['=', ':']), out.last_mut()) {
            section.pairs.push(pair(key, value));
        }
    }
    out
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    let lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    lines.filter(|l| !l.is_empty() && !l.starts_with(['#', ';']))
}

fn pair(key: &str, value: &str) -> (String, String) {
    (key.trim().to_lowercase(), value.trim().to_string())
}

/// A name without a slash is of a file anywhere; `**` crosses directories wherever it is.
fn globs(name: &str) -> Vec<GlobMatcher> {
    let anywhere = !name.contains('/');
    let glob = |pattern: String| {
        let pattern = pattern.trim_start_matches('/');
        let mut parts: Vec<String> = pattern.split('/').map(crossing).collect();
        if anywhere {
            parts.insert(0, "**".into());
        }
        let pattern = parts.join("/");
        let mut glob = GlobBuilder::new(&pattern);
        glob.literal_separator(true).backslash_escape(true);
        Some(glob.build().ok()?.compile_matcher())
    };
    expand(name).into_iter().filter_map(glob).collect()
}

fn crossing(part: &str) -> String {
    match part.strip_prefix("**") {
        Some("") | None => part.to_string(),
        Some(rest) => format!("**/*{rest}"),
    }
}

/// `*.{js,ts}` as `*.js` and `*.ts`. Braces around one name are not a choice but themselves.
fn expand(pattern: &str) -> Vec<String> {
    let Some((open, close, commas)) = braces(pattern) else {
        return vec![pattern.to_string()];
    };
    let (before, after) = (&pattern[..open], expand(&pattern[close + 1..]));
    let mut middle = Vec::new();
    if commas.is_empty() {
        let inside = expand(&pattern[open + 1..close]);
        middle.extend(inside.iter().map(|m| format!("\\{{{m}\\}}")));
    } else {
        let mut from = open + 1;
        for to in commas.into_iter().chain([close]) {
            middle.extend(expand(&pattern[from..to]));
            from = to + 1;
        }
    }
    let with = |m: &String| -> Vec<String> { after.iter().map(|a| format!("{before}{m}{a}")).collect() };
    middle.iter().flat_map(with).collect()
}

/// The first pair of braces, and the commas between that belong to it.
fn braces(pattern: &str) -> Option<(usize, usize, Vec<usize>)> {
    let mut open = None;
    let mut depth = 0;
    let mut commas = Vec::new();
    let mut escaped = false;
    for (n, c) in pattern.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => {
                open = open.or(Some(n));
                depth += 1;
            }
            ',' if depth == 1 => commas.push(n),
            '}' if depth == 1 => return Some((open?, n, commas)),
            '}' if depth > 1 => depth -= 1,
            _ => {}
        }
    }
    None
}
