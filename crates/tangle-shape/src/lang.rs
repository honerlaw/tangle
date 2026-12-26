//! Which grammar reads a file, and the two ways a file's lines are counted.

use std::path::Path;
use tree_sitter::{Node, Parser, Tree};

/// A grammar the shape rules parse with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// `.ts`, `.mts`, `.cts`.
    TypeScript,
    /// `.tsx` and JavaScript (`.js`, `.jsx`, `.mjs`, `.cjs`), which the TSX grammar reads.
    Tsx,
    Python,
    Rust,
}

impl Lang {
    pub fn for_path(path: &Path) -> Option<Lang> {
        match path.extension()?.to_str()? {
            "ts" | "mts" | "cts" => Some(Lang::TypeScript),
            "tsx" | "js" | "jsx" | "mjs" | "cjs" => Some(Lang::Tsx),
            "py" | "pyi" => Some(Lang::Python),
            "rs" => Some(Lang::Rust),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::Python => "python",
            Lang::Rust => "rust",
        }
    }

    pub fn is_typescript_family(self) -> bool {
        matches!(self, Lang::TypeScript | Lang::Tsx)
    }

    /// The tree-sitter grammar.
    pub fn grammar(self) -> tree_sitter::Language {
        match self {
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
        }
    }

    pub fn parse(self, source: &str) -> Option<Tree> {
        let language = self.grammar();
        let mut parser = Parser::new();
        parser.set_language(&language).ok()?;
        // Tree-sitter's lexers read a NUL byte as the end of input, which would end a comment
        // or string early; a space is the same width, so every position stays put.
        if source.contains('\0') {
            return parser.parse(source.replace('\0', " "), None);
        }
        parser.parse(source, None)
    }
}

/// A TypeScript declaration file: types only, no code of its own.
pub fn is_declaration(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    [".d.ts", ".d.mts", ".d.cts"].iter().any(|s| name.ends_with(s))
}

/// Whether a node is a comment (every grammar names its comment kinds `*comment*`).
pub fn is_comment(node: Node<'_>) -> bool {
    node.kind().contains("comment")
}

/// Lines as Python's `str.splitlines()` counts them: every line break (`\n`, `\r\n`, `\r`,
/// `\v`, `\f`, `\x1c`–`\x1e`, `\x85`, ` `, ` `) ends a line, and a final break adds
/// no empty line.
pub fn physical_lines(text: &str) -> usize {
    let mut lines = 0;
    let mut open = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines += 1;
                open = false;
            }
            '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                lines += 1;
                open = false;
            }
            _ => open = true,
        }
    }
    lines + usize::from(open)
}

/// Lines as ESLint's `max-lines` counts them with `skipBlankLines` and `skipComments`: a line
/// counts when it holds a non-whitespace character outside every comment. Lines break at
/// `\n`, `\r\n`, `\r`, ` ` and ` `, as ESLint splits them.
pub fn code_lines(lang: Lang, text: &str) -> Option<usize> {
    let tree = lang.parse(text)?;
    // Byte ranges of every comment, in order.
    let mut comments: Vec<(usize, usize)> = Vec::new();
    let mut cursor = tree.walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        if is_comment(node) {
            comments.push((node.start_byte(), node.end_byte()));
            continue;
        }
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    comments.sort_unstable();
    let mut count = 0;
    let mut has_code = false;
    let mut next_comment = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let line_break = match c {
            '\r' => {
                if chars.peek().is_some_and(|(_, n)| *n == '\n') {
                    chars.next();
                }
                true
            }
            '\n' | '\u{2028}' | '\u{2029}' => true,
            _ => false,
        };
        if line_break {
            count += usize::from(has_code);
            has_code = false;
            continue;
        }
        while next_comment < comments.len() && comments[next_comment].1 <= i {
            next_comment += 1;
        }
        let in_comment = comments.get(next_comment).is_some_and(|(s, e)| *s <= i && i < *e);
        if !in_comment && !c.is_whitespace() && c != '\u{feff}' {
            has_code = true;
        }
    }
    Some(count + usize::from(has_code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_lines_match_python_splitlines() {
        assert_eq!(physical_lines(""), 0);
        assert_eq!(physical_lines("a"), 1);
        assert_eq!(physical_lines("a\n"), 1);
        assert_eq!(physical_lines("a\n\n"), 2);
        assert_eq!(physical_lines("a\r\nb\rc\x0cd"), 4);
    }

    #[test]
    fn code_lines_skip_blank_and_comment_only_lines() {
        let src = "// head\nconst a = 1; // tail\n\n/* one\n   two */\nconst b = `\n\n x`; /* c */\n  /* a */ f();\n";
        // `const a`, `const b = \``, ` x\`;`, `f();`: the blank line inside the template is blank.
        assert_eq!(code_lines(Lang::TypeScript, src), Some(4));
        assert_eq!(code_lines(Lang::Python, "# c\nx = 1\n\n\"\"\"doc\"\"\"\n"), Some(2));
        // A NUL inside a comment does not end it.
        assert_eq!(code_lines(Lang::TypeScript, "// a \0 b\n// c\nx;\n"), Some(1));
    }
}
