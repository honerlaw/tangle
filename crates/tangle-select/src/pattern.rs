//! `pattern = "..."`: ast-grep code patterns over tangle's tree-sitter grammars.
//!
//! A pattern is code in the file's own language, with metavariables: `$NAME` matches one node
//! and `$$$` any number of nodes, so `console.log($$$)` finds every `console.log` call and
//! `os.environ[$KEY]` every environment read. `capture = "KEY"` selects the text a
//! metavariable matched instead of the whole match. Comments and formatting never matter.

use anyhow::{Result, anyhow};
use ast_grep_core::matcher::PatternBuilder;
use ast_grep_core::tree_sitter::{LanguageExt, StrDoc, TSLanguage};
use ast_grep_core::{AstGrep, Language, Pattern, PatternError};
use std::borrow::Cow;
use tangle_shape::Lang;

/// A tangle language as an ast-grep language.
#[derive(Clone, Copy)]
struct Grammar(Lang);

/// Python and Rust cannot spell `$` in an identifier, so their metavariables are rewritten to
/// a character their grammars accept, as ast-grep's own language support does.
const EXPANDO: char = 'µ';

impl Language for Grammar {
    fn pre_process_pattern<'q>(&self, query: &'q str) -> Cow<'q, str> {
        match self.0 {
            Lang::Python | Lang::Rust => Cow::Owned(query.replace('$', &EXPANDO.to_string())),
            _ => Cow::Borrowed(query),
        }
    }

    fn expando_char(&self) -> char {
        match self.0 {
            Lang::Python | Lang::Rust => EXPANDO,
            _ => '$',
        }
    }

    fn kind_to_id(&self, kind: &str) -> u16 {
        self.get_ts_language().id_for_node_kind(kind, true)
    }

    fn field_to_id(&self, field: &str) -> Option<u16> {
        self.get_ts_language().field_id_for_name(field).map(|f| f.get())
    }

    fn build_pattern(&self, builder: &PatternBuilder) -> Result<Pattern, PatternError> {
        builder.build(|src| StrDoc::try_new(src, *self))
    }
}

impl LanguageExt for Grammar {
    fn get_ts_language(&self) -> TSLanguage {
        self.0.grammar()
    }
}

/// A compiled pattern for one language.
pub struct CodePattern {
    lang: Lang,
    pattern: Pattern,
}

/// One match: the matched (or captured) text and its 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub text: String,
    pub line: u32,
}

impl CodePattern {
    pub fn new(lang: Lang, source: &str) -> Result<Self> {
        let pattern = Pattern::try_new(source, Grammar(lang))
            .map_err(|e| anyhow!("pattern `{source}` is not valid {}: {e}", lang.name()))?;
        Ok(CodePattern { lang, pattern })
    }

    /// Every match in `source`, in document order. With `capture`, the text that
    /// metavariable matched (a match without it is skipped).
    pub fn find(&self, source: &str, capture: Option<&str>) -> Vec<Match> {
        self.find_where(source, capture, &[])
    }

    /// [`CodePattern::find`], keeping only matches whose metavariables' text matches each
    /// constraint (`("M", ^(info|debug)$)`).
    pub fn find_where(
        &self,
        source: &str,
        capture: Option<&str>,
        constraints: &[(String, regex::Regex)],
    ) -> Vec<Match> {
        let source: Cow<str> = if source.contains('\0') {
            Cow::Owned(source.replace('\0', " "))
        } else {
            Cow::Borrowed(source)
        };
        let root = AstGrep::new(source.as_ref(), Grammar(self.lang));
        let root_node = root.root();
        root_node
            .find_all(&self.pattern)
            .filter(|m| {
                constraints.iter().all(|(var, re)| {
                    let env = m.get_env();
                    // A `$$$NAME` metavariable matches several nodes: test their text joined.
                    let text = match env.get_match(var) {
                        Some(n) => Some(n.text().to_string()),
                        None => {
                            let nodes = env.get_multiple_matches(var);
                            (!nodes.is_empty()).then(|| {
                                nodes
                                    .iter()
                                    .map(|n| n.text().to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            })
                        }
                    };
                    text.is_some_and(|t| re.is_match(&t))
                })
            })
            .filter_map(|m| {
                let node = match capture {
                    Some(var) => m.get_env().get_match(var).cloned()?,
                    None => m.get_node().clone(),
                };
                Some(Match {
                    text: node.text().to_string(),
                    line: node.start_pos().line() as u32 + 1,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_code_not_text() {
        let ts = "// console.log(1)\nconsole.log('a', b);\nlogger.info(x);\nconst s = 'console.log(2)';\n";
        let p = CodePattern::new(Lang::TypeScript, "console.log($$$)").unwrap();
        let found = p.find(ts, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);

        let py = "import os\nA = os.environ['A']\nB = os.environ.get('B')\nC = os.environ[\n    'C'\n]\n";
        let p = CodePattern::new(Lang::Python, "os.environ[$KEY]").unwrap();
        let keys: Vec<String> = p.find(py, Some("KEY")).into_iter().map(|m| m.text).collect();
        assert_eq!(keys, ["'A'", "'C'"]);

        // Python cannot spell an argument after a keyword argument, so "passes `host=`
        // anywhere" is a constraint on all the arguments.
        let logs =
            "logger.info('a', host=h)\nself.log.warning('b', host=h, n=1)\nclient.get('c', host=h)\nlogger.info('d')\n";
        let p = CodePattern::new(Lang::Python, "$R.$M($$$ARGS)").unwrap();
        let only = [
            ("M".to_string(), regex::Regex::new("^(info|warning)$").unwrap()),
            ("R".to_string(), regex::Regex::new("(?i)log").unwrap()),
            ("ARGS".to_string(), regex::Regex::new(r"(?:^|,\s*)host\s*=").unwrap()),
        ];
        let lines: Vec<u32> = p.find_where(logs, None, &only).into_iter().map(|m| m.line).collect();
        assert_eq!(lines, [1, 2]);

        let rs = "fn f() { let x = std::env::var(\"X\"); }\n";
        let p = CodePattern::new(Lang::Rust, "std::env::var($NAME)").unwrap();
        assert_eq!(p.find(rs, Some("NAME"))[0].text, "\"X\"");
    }
}
