//! `copied-code`: copied tokens per file pair, held by the baseline.
//!
//! - **Tokens** are tree-sitter leaves with comments dropped (a string literal is one token),
//!   compared exactly over a rolling window of `min-tokens` (default 100), within one language
//!   family: TypeScript, TSX and JavaScript compare with each other; Python and Rust only with
//!   themselves.
//! - **Anchoring**: files are read in sorted path order and every window is anchored to its
//!   first occurrence, so a block several files share is reported as (first copy, each other
//!   copy), whatever order the files were listed in. Expanding a block to every pair would
//!   invent pairs nobody copied.
//! - **Accounting**: one finding per unordered file pair (a copy inside one file pairs the file
//!   with itself) whose quantity is the sum of the tokens of every copy between them. Under the
//!   exact ratchet a new pair, a grown pair and a pair below its entry all fail.
//! - **Trust floors**: every `paths` entry must contribute a file and the scan must read at
//!   least `min-files`, or the run is an error: a scan that read less than it should would pass
//!   on what is left.
//!
//! The numbers are tangle's own (jscpd's Prism tokens differ), so a repository re-measures its
//! baseline when it adopts the rule.

use crate::lang::{Lang, is_comment};
use crate::select::FileSet;
use rayon::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use tangle_core::conventions::is_record;
use tangle_core::{
    Finding, RelatedLocation, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint,
};
use tree_sitter::Node;

pub const COPIED_CODE: RuleInfo = RuleInfo {
    id: "copied-code",
    summary: "Copied tokens between two files (or inside one), per file pair",
    default_severity: Severity::Error,
    options: &["paths", "exclude", "extensions", "min-tokens", "min-files"],
};

const DEFAULT_EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "py", "rs"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Options {
    #[serde(default)]
    paths: Vec<String>,
    /// Default: the project's `tests` globs.
    #[serde(default)]
    exclude: Option<Vec<String>>,
    #[serde(default)]
    extensions: Option<Vec<String>>,
    #[serde(default = "default_min_tokens")]
    min_tokens: usize,
    #[serde(default)]
    min_files: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            paths: Vec::new(),
            exclude: None,
            extensions: None,
            min_tokens: default_min_tokens(),
            min_files: 0,
        }
    }
}

fn default_min_tokens() -> usize {
    100
}

pub struct CopiedCode;

impl Rule for CopiedCode {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![COPIED_CODE]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = ctx.severity(&COPIED_CODE) else {
            return Ok(Vec::new());
        };
        let o: Options = ctx.options(COPIED_CODE.id)?;
        if o.min_tokens == 0 {
            anyhow::bail!("[rules.copied-code] min-tokens must be at least 1");
        }
        let extensions: Vec<String> = o
            .extensions
            .clone()
            .unwrap_or_else(|| DEFAULT_EXTENSIONS.iter().map(|s| s.to_string()).collect());
        for e in &extensions {
            if Lang::for_path(Path::new(&format!("x.{e}"))).is_none() {
                anyhow::bail!("[rules.copied-code] extensions: tangle cannot tokenize `.{e}` files");
            }
        }
        let set = FileSet::for_rule(
            COPIED_CODE.id,
            &o.paths,
            o.exclude.as_deref(),
            &ws.config().test_patterns(),
        )?;
        let files = set.select(ws.files(), |f| {
            f.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.iter().any(|x| x == e))
                && !is_record(f)
        })?;
        if files.len() < o.min_files {
            anyhow::bail!(
                "[rules.copied-code] scanned {} files, below min-files ({}): the scan read less than it should",
                files.len(),
                o.min_files
            );
        }
        let project = ws.project();
        let sources: Vec<(PathBuf, String)> = files
            .par_iter()
            .map(|rel| Ok(((*rel).clone(), project.read(rel)?)))
            .collect::<anyhow::Result<_>>()?;
        let clones = detect(&sources, o.min_tokens);
        Ok(findings(&clones, severity))
    }
}

/// One copy: `tokens` tokens of `copy` repeat `anchor` (the first occurrence).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Duplicate {
    pub anchor: PathBuf,
    pub anchor_lines: (u32, u32),
    pub copy: PathBuf,
    pub copy_lines: (u32, u32),
    pub tokens: usize,
}

/// A file's tokens: a hash of each token's text and the line it starts on.
struct Tokens {
    hashes: Vec<u64>,
    lines: Vec<u32>,
}

/// Every copy of at least `min_tokens` tokens among `sources`, which may come in any order.
pub fn detect(sources: &[(PathBuf, String)], min_tokens: usize) -> Vec<Duplicate> {
    let mut order: Vec<usize> = (0..sources.len()).collect();
    order.sort_by(|&a, &b| sources[a].0.cmp(&sources[b].0));
    let tokens: Vec<Tokens> = order
        .par_iter()
        .map(|&i| tokenize(&sources[i].0, &sources[i].1))
        .collect();
    let path = |f: usize| &sources[order[f]].0;

    let m = min_tokens;
    let base: u64 = 0x100_0000_01b3;
    let top = (0..m - 1).fold(1u64, |acc, _| acc.wrapping_mul(base));
    let window = |t: &[u64]| t.iter().fold(0u64, |h, &x| h.wrapping_mul(base).wrapping_add(x));
    // First occurrence of each window: (file, start token).
    let mut first: HashMap<u64, (u32, u32)> = HashMap::new();
    let mut clones = Vec::new();
    for (f, toks) in tokens.iter().enumerate() {
        let n = toks.hashes.len();
        if n < m {
            continue;
        }
        let mut i = 0;
        let mut h = window(&toks.hashes[..m]);
        while i + m <= n {
            let hit = first.get(&h).copied().filter(|&(af, ap)| {
                let (af, ap) = (af as usize, ap as usize);
                let same_file_ok = af != f || ap + m <= i;
                same_file_ok && tokens[af].hashes[ap..ap + m] == toks.hashes[i..i + m]
            });
            match hit {
                Some((af, ap)) => {
                    let (af, ap) = (af as usize, ap as usize);
                    let anchor = &tokens[af];
                    let mut len = m;
                    while i + len < n
                        && ap + len < anchor.hashes.len()
                        && !(af == f && ap + len >= i)
                        && anchor.hashes[ap + len] == toks.hashes[i + len]
                    {
                        len += 1;
                    }
                    clones.push(Duplicate {
                        anchor: path(af).clone(),
                        anchor_lines: (anchor.lines[ap], anchor.lines[ap + len - 1]),
                        copy: path(f).clone(),
                        copy_lines: (toks.lines[i], toks.lines[i + len - 1]),
                        tokens: len,
                    });
                    i += len;
                    if i + m <= n {
                        h = window(&toks.hashes[i..i + m]);
                    }
                }
                None => {
                    first.entry(h).or_insert((f as u32, i as u32));
                    if i + m < n {
                        h = h
                            .wrapping_sub(toks.hashes[i].wrapping_mul(top))
                            .wrapping_mul(base)
                            .wrapping_add(toks.hashes[i + m]);
                    }
                    i += 1;
                }
            }
        }
    }
    clones
}

/// Tree-sitter leaves, comments dropped, a string literal as one token.
fn tokenize(path: &Path, text: &str) -> Tokens {
    let mut out = Tokens {
        hashes: Vec::new(),
        lines: Vec::new(),
    };
    let Some(lang) = Lang::for_path(path) else { return out };
    let Some(tree) = lang.parse(text) else { return out };
    let family = if lang.is_typescript_family() { "ts" } else { lang.name() };
    let src = text.as_bytes();
    let mut cursor = tree.walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if is_comment(node) || node.is_missing() {
            continue;
        }
        if node.child_count() == 0 || atomic_string(node) {
            let bytes = &src[node.start_byte()..node.end_byte()];
            if bytes.is_empty() {
                continue;
            }
            let mut hasher = std::hash::DefaultHasher::new();
            // The language family is part of each token, so a list of strings a TypeScript and
            // a Python file both spell out never pairs them: neither can share the other's code.
            family.hash(&mut hasher);
            bytes.hash(&mut hasher);
            out.hashes.push(hasher.finish());
            out.lines.push(node.start_position().row as u32 + 1);
            continue;
        }
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

/// A string literal without interpolation is one token.
fn atomic_string(node: Node<'_>) -> bool {
    if !matches!(node.kind(), "string" | "string_literal" | "raw_string_literal") {
        return false;
    }
    let mut c = node.walk();
    node.named_children(&mut c).all(|n| {
        matches!(
            n.kind(),
            "string_fragment" | "string_content" | "escape_sequence" | "string_start" | "string_end"
        )
    })
}

/// One finding per file pair, quantity = copied tokens.
fn findings(clones: &[Duplicate], severity: Severity) -> Vec<Finding> {
    let mut pairs: BTreeMap<(PathBuf, PathBuf), Vec<&Duplicate>> = BTreeMap::new();
    for c in clones {
        let key = if c.anchor <= c.copy {
            (c.anchor.clone(), c.copy.clone())
        } else {
            (c.copy.clone(), c.anchor.clone())
        };
        pairs.entry(key).or_default().push(c);
    }
    pairs
        .into_iter()
        .map(|((a, b), copies)| {
            let tokens: usize = copies.iter().map(|c| c.tokens).sum();
            let (sa, sb) = (slash(&a), slash(&b));
            let between = if a == b {
                format!("inside {sa}")
            } else {
                format!("between {sa} and {sb}")
            };
            let first = copies[0];
            Finding {
                rule_id: COPIED_CODE.id.to_string(),
                severity,
                message: format!(
                    "{tokens} copied tokens {between} ({} {}): share the code instead",
                    copies.len(),
                    if copies.len() == 1 { "copy" } else { "copies" }
                ),
                location: site(&first.copy, first.copy_lines),
                related: copies
                    .iter()
                    .flat_map(|c| {
                        [
                            RelatedLocation {
                                site: site(&c.anchor, c.anchor_lines),
                                message: format!("{} tokens first written here", c.tokens),
                            },
                            RelatedLocation {
                                site: site(&c.copy, c.copy_lines),
                                message: format!("{} tokens copied here", c.tokens),
                            },
                        ]
                    })
                    .collect(),
                fingerprint: fingerprint(COPIED_CODE.id, &[sa.clone(), sb.clone()]),
                metric: None,
                members: Vec::new(),
                quantity: Some(tokens as u64),
            }
        })
        .collect()
}

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn site(file: &Path, (start, end): (u32, u32)) -> Site {
    Site {
        file: file.to_path_buf(),
        span: Span {
            start_line: start,
            start_column: 1,
            end_line: end,
            end_column: 1,
        },
    }
}
