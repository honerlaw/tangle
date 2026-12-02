//! `const = "NAME"`: the literal value of a module-level constant in TypeScript/JavaScript,
//! Python or Rust, read from the syntax tree. Nothing is evaluated.
//!
//! - **Strings, numbers and booleans** give one item.
//! - **Arrays, lists, tuples and sets** give one item per element, flattened.
//! - **Objects and dicts** give their keys.
//! - **Wrappers** are read through when they hold one literal: `as const`, `satisfies T`, a
//!   Rust `&[...]`, and the constructors `new Set([...])`, `Object.freeze(...)`,
//!   `frozenset(...)`, `set(...)`, `tuple(...)` and `list(...)`.
//!
//! Anything else (a call, a name, a computed value) is an error naming what was found: the
//! check needs a literal, not a guess.

use anyhow::{Result, anyhow, bail};
use tangle_shape::Lang;
use tree_sitter::Node;

/// One selected value and its 1-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Literal {
    pub value: String,
    pub line: u32,
}

/// The items of constant `name` in `source`, or `None` when the file does not define it.
pub fn constant(lang: Lang, source: &str, name: &str) -> Result<Option<Vec<Literal>>> {
    let tree = lang
        .parse(source)
        .ok_or_else(|| anyhow!("cannot parse as {}", lang.name()))?;
    let root = tree.root_node();
    let Some(value) = find(lang, root, source, name) else {
        return Ok(None);
    };
    let mut out = Vec::new();
    items(value, source, &mut out).map_err(|e| anyhow!("constant `{name}` {e}"))?;
    Ok(Some(out))
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn line(node: Node<'_>) -> u32 {
    node.start_position().row as u32 + 1
}

/// The value node of the module-level constant `name`.
fn find<'t>(lang: Lang, root: Node<'t>, source: &str, name: &str) -> Option<Node<'t>> {
    let mut cursor = root.walk();
    for stmt in root.named_children(&mut cursor) {
        let found = match lang {
            Lang::TypeScript | Lang::Tsx => {
                let decl = if stmt.kind() == "export_statement" {
                    stmt.child_by_field_name("declaration")
                } else {
                    Some(stmt)
                };
                decl.filter(|d| matches!(d.kind(), "lexical_declaration" | "variable_declaration"))
                    .and_then(|d| {
                        let mut c = d.walk();
                        d.named_children(&mut c)
                            .filter(|v| v.kind() == "variable_declarator")
                            .find(|v| v.child_by_field_name("name").is_some_and(|n| text(n, source) == name))
                            .and_then(|v| v.child_by_field_name("value"))
                    })
            }
            Lang::Python => (stmt.kind() == "expression_statement")
                .then(|| stmt.named_child(0))
                .flatten()
                .filter(|a| a.kind() == "assignment")
                .filter(|a| a.child_by_field_name("left").is_some_and(|l| text(l, source) == name))
                .and_then(|a| a.child_by_field_name("right")),
            Lang::Rust => matches!(stmt.kind(), "const_item" | "static_item")
                .then_some(stmt)
                .filter(|i| i.child_by_field_name("name").is_some_and(|n| text(n, source) == name))
                .and_then(|i| i.child_by_field_name("value")),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Constructors read through when they wrap one literal.
const WRAPPERS: &[&str] = &["Set", "Object.freeze", "frozenset", "set", "tuple", "list"];

fn items(node: Node<'_>, source: &str, out: &mut Vec<Literal>) -> std::result::Result<(), String> {
    let kind = node.kind();
    match kind {
        // Strings.
        "string" | "template_string" | "string_literal" | "raw_string_literal" => out.push(Literal {
            value: string(node, source)?,
            line: line(node),
        }),
        "concatenated_string" => {
            let mut s = String::new();
            let mut c = node.walk();
            for part in node.named_children(&mut c) {
                s.push_str(&string(part, source)?);
            }
            out.push(Literal {
                value: s,
                line: line(node),
            });
        }
        // Numbers and booleans, as written.
        "number" | "integer" | "float" | "integer_literal" | "float_literal" | "true" | "false" | "boolean_literal"
        | "none" | "null" => out.push(Literal {
            value: text(node, source).to_string(),
            line: line(node),
        }),
        "unary_expression" | "unary_operator" if text(node, source).starts_with('-') => out.push(Literal {
            value: text(node, source).replace(' ', ""),
            line: line(node),
        }),
        // Sequences, flattened.
        "array" | "list" | "tuple" | "set" | "array_expression" | "tuple_expression" => {
            let mut c = node.walk();
            for el in node.named_children(&mut c).filter(|n| !is_comment(*n)) {
                items(el, source, out)?;
            }
        }
        // Mappings: their keys.
        "object" | "dictionary" => {
            let mut c = node.walk();
            for pair in node.named_children(&mut c).filter(|n| !is_comment(*n)) {
                let key = match pair.kind() {
                    "pair" => pair.child_by_field_name("key"),
                    "shorthand_property_identifier" => Some(pair),
                    other => return Err(format!("has a `{other}` entry, not a literal key")),
                }
                .ok_or("has an entry without a key")?;
                match key.kind() {
                    "property_identifier" | "shorthand_property_identifier" | "identifier" => out.push(Literal {
                        value: text(key, source).to_string(),
                        line: line(key),
                    }),
                    _ => items(key, source, out)?,
                }
            }
        }
        // Wrappers around one literal.
        "as_expression" | "satisfies_expression" | "parenthesized_expression" | "reference_expression" => {
            let inner = node
                .named_child(0)
                .filter(|n| kind != "reference_expression" || n.kind() != "mutable_specifier")
                .or_else(|| node.child_by_field_name("value"))
                .ok_or("is empty")?;
            let inner = if kind == "reference_expression" {
                node.child_by_field_name("value").unwrap_or(inner)
            } else {
                inner
            };
            items(inner, source, out)?;
        }
        "new_expression" | "call_expression" | "call" => {
            let callee = node
                .child_by_field_name("constructor")
                .or_else(|| node.child_by_field_name("function"))
                .map(|c| text(c, source))
                .unwrap_or_default();
            let args = node.child_by_field_name("arguments").ok_or("is a call")?;
            let mut c = args.walk();
            let args: Vec<Node> = args.named_children(&mut c).filter(|n| !is_comment(*n)).collect();
            if !WRAPPERS.contains(&callee) || args.len() > 1 {
                return Err(format!("is a call to `{callee}`, not a literal"));
            }
            if let Some(arg) = args.first() {
                items(*arg, source, out)?;
            }
        }
        "expression_list" => {
            // Python `X = "a", "b"` is a tuple without parentheses.
            let mut c = node.walk();
            for el in node.named_children(&mut c) {
                items(el, source, out)?;
            }
        }
        other => return Err(format!("is a `{other}`, not a literal")),
    }
    Ok(())
}

fn is_comment(n: Node<'_>) -> bool {
    n.kind().contains("comment")
}

/// A string literal's value, with escapes decoded. Interpolation is not a literal.
fn string(node: Node<'_>, source: &str) -> std::result::Result<String, String> {
    let mut s = String::new();
    let mut c = node.walk();
    let parts: Vec<Node> = node.named_children(&mut c).collect();
    for part in parts {
        match part.kind() {
            "string_fragment" | "string_content" => s.push_str(text(part, source)),
            "escape_sequence" => s.push_str(&unescape(text(part, source))),
            "string_start" | "string_end" => {}
            "interpolation" | "template_substitution" => return Err("interpolates a value".into()),
            other => return Err(format!("holds a `{other}`")),
        }
    }
    Ok(s)
}

fn unescape(e: &str) -> String {
    match e {
        "\\n" => "\n".into(),
        "\\t" => "\t".into(),
        "\\r" => "\r".into(),
        "\\0" => "\0".into(),
        "\\\\" => "\\".into(),
        "\\'" => "'".into(),
        "\\\"" => "\"".into(),
        "\\`" => "`".into(),
        _ => {
            let hex = e
                .trim_start_matches("\\u{")
                .trim_start_matches("\\u")
                .trim_start_matches("\\x")
                .trim_end_matches('}');
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
                .unwrap_or_else(|| e.to_string())
        }
    }
}

/// `constant`, failing when the file does not define it.
pub fn require(lang: Lang, source: &str, name: &str) -> Result<Vec<Literal>> {
    match constant(lang, source, name)? {
        Some(v) => Ok(v),
        None => bail!("defines no module-level constant `{name}`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(lang: Lang, src: &str, name: &str) -> Vec<String> {
        require(lang, src, name).unwrap().into_iter().map(|l| l.value).collect()
    }

    #[test]
    fn typescript_constants() {
        let src = "import x from 'y';\nexport const KINDS = ['a', \"b\\n\", `c`] as const;\nconst N = 42;\nconst S = new Set(['p', 'q']);\nexport const M = Object.freeze({ one: 1, 'two-x': 2, three });\nconst BAD = compute();\n";
        assert_eq!(values(Lang::TypeScript, src, "KINDS"), ["a", "b\n", "c"]);
        assert_eq!(values(Lang::TypeScript, src, "N"), ["42"]);
        assert_eq!(values(Lang::TypeScript, src, "S"), ["p", "q"]);
        assert_eq!(values(Lang::TypeScript, src, "M"), ["one", "two-x", "three"]);
        let err = require(Lang::TypeScript, src, "BAD").unwrap_err().to_string();
        assert!(err.contains("call to `compute`"), "{err}");
        assert_eq!(constant(Lang::TypeScript, src, "MISSING").unwrap(), None);
        let lines: Vec<u32> = require(Lang::TypeScript, src, "KINDS")
            .unwrap()
            .iter()
            .map(|l| l.line)
            .collect();
        assert_eq!(lines, [2, 2, 2]);
    }

    #[test]
    fn python_constants() {
        let src = "VERSION = 3\nNAMES: tuple[str, ...] = (\n    'a',\n    \"b\" 'c',\n)\nPAIRS = frozenset({'x', 'y'})\nMAP = {'k': 1, 2: 'v'}\nNEG = -1\nF = f'{x}'\n";
        assert_eq!(values(Lang::Python, src, "VERSION"), ["3"]);
        assert_eq!(values(Lang::Python, src, "NAMES"), ["a", "bc"]);
        assert_eq!(values(Lang::Python, src, "PAIRS"), ["x", "y"]);
        assert_eq!(values(Lang::Python, src, "MAP"), ["k", "2"]);
        assert_eq!(values(Lang::Python, src, "NEG"), ["-1"]);
        assert!(
            require(Lang::Python, src, "F")
                .unwrap_err()
                .to_string()
                .contains("interpolates")
        );
        let lines: Vec<u32> = require(Lang::Python, src, "NAMES")
            .unwrap()
            .iter()
            .map(|l| l.line)
            .collect();
        assert_eq!(lines, [3, 4]);
    }

    #[test]
    fn rust_constants() {
        let src = "pub const ROLES: &[&str] = &[\"a\", r\"b\"];\nstatic PORT: u16 = 8080;\nconst PAIR: (i32, bool) = (-3, true);\n";
        assert_eq!(values(Lang::Rust, src, "ROLES"), ["a", "b"]);
        assert_eq!(values(Lang::Rust, src, "PORT"), ["8080"]);
        assert_eq!(values(Lang::Rust, src, "PAIR"), ["-3", "true"]);
    }
}
