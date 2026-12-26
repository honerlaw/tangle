//! A linter's path patterns as tangle globs, never matching more than the linter did.
//!
//! tangle's `*` crosses `/`; Biome's and ty's stay inside one segment. A pattern means the same
//! in both only when each segment is a literal or a whole `**`, or the last is `*<literal>`
//! right after a `**` (`**/*.test.ts`): anything else matching across `/` in tangle would also
//! take files under a directory named like the file (`**/test_*.py` takes `test_utils/prod.py`).
//! Ruff's `*` crosses `/` too, except that it matches a pattern without `/` against basenames.

use crate::owned::{expand_braces, segment_globs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Ruff,
    /// Biome and ty: `*` stays inside a segment.
    Segment {
        classes: bool,
    },
}

pub const BIOME: Dialect = Dialect::Segment { classes: false };
pub const TY: Dialect = Dialect::Segment { classes: true };

/// `pattern`, of a config in `dir` (root-relative, `""` for the root), as a tangle glob.
///
/// # Errors
///
/// Why it is not carried.
pub fn carry(pattern: &str, dir: &str, dialect: Dialect) -> Result<String, &'static str> {
    if pattern.starts_with('!') {
        return Err("a negated pattern has no tangle glob");
    }
    // `./gen.py` is the one beside the config; `gen.py` is any of that name.
    let basename = !pattern.contains('/');
    let pattern = pattern.trim_start_matches("./");
    if pattern.is_empty() || pattern.starts_with(['/', '~']) || pattern.split('/').any(|s| s == "..") {
        return Err("it reaches outside its config's directory");
    }
    if ["**", "**/*", "*"].contains(&pattern) || (dialect != BIOME && ["*.py", "**/*.py"].contains(&pattern)) {
        return Err("it covers every file, and tangle turns no rule off everywhere");
    }
    let last = pattern.rsplit('/').next().unwrap_or(pattern);
    if !last.contains(['*', '.', '?', '[', '{']) {
        return Err("it names a directory: write `<directory>/**`");
    }
    let glob = match dialect {
        Dialect::Ruff if basename => format!("**/{pattern}"),
        Dialect::Segment { classes: true } if basename => return Err("ty matches it at any depth"),
        _ => pattern.to_string(),
    };
    let crosses = dialect == Dialect::Ruff && !basename;
    if !crosses && !expand_braces(&glob).is_some_and(|all| all.iter().all(|g| same_in_both(g))) {
        return Err("tangle's `*` also matches across `/`, so it would cover more files");
    }
    let glob = if dir.is_empty() {
        glob
    } else {
        format!("{}/{glob}", globset::escape(dir))
    };
    let classes = dialect != BIOME;
    if segment_globs(&glob, classes).is_none() {
        return Err("`tangle sync` could not write it back into the tool's config");
    }
    Ok(glob)
}

/// Whether a brace-free pattern matches the same paths whether or not its `*` crosses `/`.
fn same_in_both(glob: &str) -> bool {
    let segments: Vec<&str> = glob.split('/').collect();
    let literal = |s: &str| !s.contains(['*', '?', '[', ']']);
    segments.iter().enumerate().all(|(n, s)| {
        let tail = n + 1 == segments.len() && n > 0 && segments[n - 1] == "**";
        literal(s) || *s == "**" || (tail && s.strip_prefix('*').is_some_and(literal))
    })
}
