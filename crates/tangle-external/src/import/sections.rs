//! The sections of an `.editorconfig`, and the files each one names.

use globset::{GlobBuilder, GlobMatcher};
use std::path::Path;

pub struct Section {
    pub name: String,
    pub pairs: Vec<(String, String)>,
    /// `None` when tangle does not read such a name.
    globs: Option<Vec<GlobMatcher>>,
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
        self.globs.iter().flatten().any(|g| g.is_match(rel))
    }

    pub fn is_read(&self) -> bool {
        self.globs.is_some()
    }
}

/// The sections as Biome reads them: as Prettier 3 does, but a name with a slash first is of none,
/// and a section named twice is two.
pub fn biome(text: &str) -> Option<Vec<Section>> {
    let mut out = parsed(text, false)?;
    for s in out.iter_mut().filter(|s| s.name.starts_with('/')) {
        s.globs = Some(Vec::new());
    }
    Some(out)
}

/// The sections as Prettier 3 reads them: one line it cannot parse and it takes
/// nothing from the file. A section named twice is one, where it was first.
pub fn strict(text: &str) -> Option<Vec<Section>> {
    parsed(text, true)
}

/// `once` says whether a name counts once.
fn parsed(text: &str, once: bool) -> Option<Vec<Section>> {
    let mut out: Vec<Section> = Vec::new();
    let mut at = None;
    for line in lines(text) {
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest.strip_suffix(']')?;
            at = out.iter().position(|s| once && s.name == name).or_else(|| {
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

/// The most names one section may come to: more is no section a person wrote.
const MOST: usize = 256;

/// A name without a slash is of a file anywhere; `**` crosses directories wherever it is.
/// `None` for a pattern tangle does not read.
fn globs(name: &str) -> Option<Vec<GlobMatcher>> {
    let extended = ["@(", "+(", "!(", "?(", "*("].iter().any(|e| name.contains(e));
    if extended || name.matches('{').count() > MOST {
        return None;
    }
    let anywhere = if name.contains('/') { "" } else { "**/" };
    let mut out = Vec::new();
    for pattern in expand(name)? {
        for crossed in crossings(pattern.trim_start_matches('/'))? {
            let pattern = format!("{anywhere}{crossed}");
            let mut glob = GlobBuilder::new(&pattern);
            glob.literal_separator(true).backslash_escape(true);
            out.push(glob.build().ok()?.compile_matcher());
        }
    }
    Some(out)
}

/// `src**` as `src*` and `src*/**/*`: a `**` that is not a whole part of the path still crosses.
fn crossings(pattern: &str) -> Option<Vec<String>> {
    let mut out = vec![String::new()];
    for (n, part) in pattern.split('/').enumerate() {
        let mut ways = vec![String::new()];
        for (n, piece) in part.split("**").enumerate() {
            let between: &[&str] = match n {
                0 => &[""],
                _ if part == "**" => &["**"],
                _ => &["*", "*/**/*"],
            };
            ways = joined(&ways, between, piece)?;
        }
        let slash = if n == 0 { "" } else { "/" };
        let ways: Vec<&str> = ways.iter().map(String::as_str).collect();
        out = out.iter().map(|o| format!("{o}{slash}")).collect();
        out = joined(&out, &ways, "")?;
    }
    Some(out)
}

/// Each of `before`, then each of `middle`, then `after`; `None` when that is too many.
fn joined(before: &[String], middle: &[&str], after: &str) -> Option<Vec<String>> {
    let with = |b: &String| -> Vec<String> { middle.iter().map(|m| format!("{b}{m}{after}")).collect() };
    (before.len() * middle.len() <= MOST).then(|| before.iter().flat_map(with).collect())
}

/// `*.{js,ts}` as `*.js` and `*.ts`. Braces around one name are not a choice but themselves.
fn expand(pattern: &str) -> Option<Vec<String>> {
    let Some((open, close, commas)) = braces(pattern) else {
        return Some(vec![pattern.to_string()]);
    };
    let mut middle = Vec::new();
    if commas.is_empty() {
        let inside = expand(&pattern[open + 1..close])?;
        middle.extend(inside.iter().map(|m| format!("\\{{{m}\\}}")));
    } else {
        let mut from = open + 1;
        for to in commas.into_iter().chain([close]) {
            middle.extend(expand(&pattern[from..to])?);
            from = to + 1;
        }
    }
    let before: Vec<String> = middle.iter().map(|m| format!("{}{m}", &pattern[..open])).collect();
    let after = expand(&pattern[close + 1..])?;
    joined(&before, &after.iter().map(String::as_str).collect::<Vec<_>>(), "")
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
