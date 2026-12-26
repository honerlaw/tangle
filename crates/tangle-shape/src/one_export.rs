//! `one-export`: a source file exports at most `max` functions (default 1).
//!
//! The two languages keep two predicates, on purpose:
//!
//! - **TypeScript/JavaScript** counts exported functions exactly as
//!   `@onerlaw/agentic-eslint-plugin`'s `one-export-per-file` does: function and class
//!   declarations, `export const` declarators initialized with an arrow, function or class
//!   expression (each declarator), `export default` of one of those, and a local
//!   `export { a, b }` list resolved to the bindings it names (type exports skipped). Not
//!   counted: re-exports (`export … from`), data, types and interfaces, overload signatures,
//!   wrapped initializers (`memo(...)`, a ternary, `as`), and `export default ident`.
//! - **Python** counts column-0 `def` / `async def` lines with a public name, as
//!   `test_one_export.py` does: underscore-prefixed functions are private, classes are not
//!   functions, and `__all__` is not read.

use crate::lang::Lang;
use crate::select::FileSet;
use rayon::prelude::*;
use serde::Deserialize;
use std::path::Path;
use tangle_core::conventions::is_record;
use tangle_core::project::build_globset;
use tangle_core::{
    Conventions, Finding, RelatedLocation, Rule, RuleContext, RuleInfo, Severity, Site, Span, Workspace, fingerprint,
};
use tree_sitter::Node;

pub const ONE_EXPORT: RuleInfo = RuleInfo {
    id: "one-export",
    summary: "A file exports more functions than `max` (TypeScript: exported functions; Python: public top-level defs)",
    default_severity: Severity::Error,
    options: &["paths", "exclude", "max"],
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Options {
    #[serde(default)]
    paths: Vec<String>,
    /// Default: [`DEFAULT_EXCLUDE`].
    #[serde(default)]
    exclude: Option<Vec<String>>,
    #[serde(default = "one")]
    max: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            paths: Vec::new(),
            exclude: None,
            max: 1,
        }
    }
}

fn one() -> usize {
    1
}

/// Left out unless `exclude` is written: an index gathers a directory's exports.
const DEFAULT_EXCLUDE: &str = "**/index.*";

/// Files a framework or a test runner shapes: never counted.
const ALWAYS_SKIPPED: [&str; 4] = ["**/__init__.py", "**/*.d.ts", "**/*.d.mts", "**/*.d.cts"];

pub struct OneExport;

impl Rule for OneExport {
    fn rules(&self) -> Vec<RuleInfo> {
        vec![ONE_EXPORT]
    }

    fn check(&self, ws: &Workspace<'_>, ctx: &RuleContext<'_>) -> anyhow::Result<Vec<Finding>> {
        let Some(severity) = ctx.severity(&ONE_EXPORT) else {
            return Ok(Vec::new());
        };
        let o: Options = ctx.options(ONE_EXPORT.id)?;
        let set = FileSet::for_rule(ONE_EXPORT.id, &o.paths, o.exclude.as_deref(), &[DEFAULT_EXCLUDE.into()])?;
        let skipped = build_globset(&ALWAYS_SKIPPED.map(String::from))?;
        let project = ws.project();
        let conventions = Conventions::load(project);
        let files = set.select(ws.files(), |f| {
            Lang::for_path(f).is_some_and(|l| l != Lang::Rust)
                && !project.is_test(f)
                && !skipped.is_match(f)
                && !is_record(f)
                && !conventions.dictates(f)
        })?;
        let findings: Vec<Option<Finding>> = files
            .par_iter()
            .map(|rel| -> anyhow::Result<Option<Finding>> {
                let text = project.read(rel)?;
                let lang = Lang::for_path(rel).expect("selected files have a language");
                let exports = if lang == Lang::Python {
                    python_public_functions(&text)
                } else {
                    typescript_exported_functions(lang, &text)
                };
                Ok((exports.len() > o.max).then(|| finding(rel, lang, &exports, o.max, severity)))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(findings.into_iter().flatten().collect())
    }
}

/// One counted export: its name (or `default`) and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub span: Span,
}

fn finding(rel: &Path, lang: Lang, exports: &[Export], max: usize, severity: Severity) -> Finding {
    let what = if lang == Lang::Python {
        "public top-level functions"
    } else {
        "exported functions"
    };
    let names: Vec<&str> = exports.iter().map(|e| e.name.as_str()).collect();
    Finding {
        rule_id: ONE_EXPORT.id.to_string(),
        severity,
        message: format!(
            "{} {what} in one file ({}): the convention allows {max}, with the file named after it; private helpers may stay, so move the others to their own files",
            exports.len(),
            names.join(", ")
        ),
        location: Site {
            file: rel.to_path_buf(),
            span: exports[max].span,
        },
        related: exports
            .iter()
            .map(|e| RelatedLocation {
                site: Site {
                    file: rel.to_path_buf(),
                    span: e.span,
                },
                message: format!("exports `{}`", e.name),
            })
            .collect(),
        fingerprint: fingerprint(ONE_EXPORT.id, &[rel.to_string_lossy().replace('\\', "/")]),
        metric: Some(exports.len() as f64),
        members: Vec::new(),
        quantity: None,
    }
}

/// Python: every line starting `def name(` or `async def name(` at column 0 with a name that
/// starts with a letter (the regex `^(async )?def ([a-zA-Z][a-zA-Z0-9_]*)\(`).
pub fn python_public_functions(text: &str) -> Vec<Export> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let rest = line.strip_prefix("async ").unwrap_or(line);
        let Some(rest) = rest.strip_prefix("def ") else {
            continue;
        };
        let name_len = rest
            .char_indices()
            .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
            .map(|(j, _)| j)
            .unwrap_or(rest.len());
        let name = &rest[..name_len];
        if name.starts_with(|c: char| c.is_ascii_alphabetic()) && rest[name_len..].starts_with('(') {
            out.push(Export {
                name: name.to_string(),
                span: line_span(i as u32 + 1),
            });
        }
    }
    out
}

fn line_span(line: u32) -> Span {
    Span {
        start_line: line,
        start_column: 1,
        end_line: line,
        end_column: 1,
    }
}

/// TypeScript/JavaScript: the exported functions `one-export-per-file` counts.
pub fn typescript_exported_functions(lang: Lang, text: &str) -> Vec<Export> {
    let Some(tree) = lang.parse(text) else {
        return Vec::new();
    };
    let src = text.as_bytes();
    let root = tree.root_node();
    let mut out = Vec::new();
    // Every export statement, nested ones too: ESLint visits the exports inside a
    // `namespace` body as well.
    let mut statements = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "export_statement" {
            statements.push(node);
        }
        let mut c = node.walk();
        let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
        stack.extend(children.into_iter().rev());
    }
    for stmt in statements {
        // A re-export names no local binding: its function lives in another file.
        if stmt.child_by_field_name("source").is_some() {
            continue;
        }
        if let Some(decl) = stmt.child_by_field_name("declaration") {
            exported_declaration(decl, src, &mut out);
            continue;
        }
        if let Some(value) = stmt.child_by_field_name("value") {
            // `export default <expression>`.
            if is_function_like(unwrap_parens(value)) {
                out.push(Export {
                    name: "default".into(),
                    span: span(value, src),
                });
            }
            continue;
        }
        if let Some(clause) = named_child_of_kind(stmt, "export_clause") {
            if has_token(stmt, "type") {
                continue; // `export type { … }`
            }
            let mut c = clause.walk();
            for spec in clause.named_children(&mut c) {
                if spec.kind() != "export_specifier" || has_token(spec, "type") {
                    continue;
                }
                let Some(local) = spec.child_by_field_name("name") else {
                    continue;
                };
                let name = text_of(local, src);
                if binding_is_function(root, &name, src) {
                    let shown = spec
                        .child_by_field_name("alias")
                        .map(|a| text_of(a, src))
                        .unwrap_or_else(|| name.clone());
                    out.push(Export {
                        name: shown,
                        span: span(spec, src),
                    });
                }
            }
        }
    }
    out
}

/// What an `export <declaration>` adds.
fn exported_declaration(decl: Node<'_>, src: &[u8], out: &mut Vec<Export>) {
    match decl.kind() {
        "lexical_declaration" | "variable_declaration" => {
            let mut c = decl.walk();
            for d in decl.named_children(&mut c) {
                if d.kind() != "variable_declarator" {
                    continue;
                }
                if d.child_by_field_name("value")
                    .is_some_and(|v| is_function_like(unwrap_parens(v)))
                {
                    let name = d
                        .child_by_field_name("name")
                        .map(|n| text_of(n, src))
                        .unwrap_or_default();
                    out.push(Export {
                        name,
                        span: span(d, src),
                    });
                }
            }
        }
        k if FUNCTION_DECLARATIONS.contains(&k) => {
            let name = decl
                .child_by_field_name("name")
                .map(|n| text_of(n, src))
                .unwrap_or_else(|| "default".into());
            out.push(Export {
                name,
                span: span(decl, src),
            });
        }
        _ => {}
    }
}

/// Declarations ESLint sees as `FunctionDeclaration` / `ClassDeclaration`.
const FUNCTION_DECLARATIONS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "class_declaration",
    "abstract_class_declaration",
];

/// Expressions ESLint sees as `ArrowFunctionExpression`, `FunctionExpression` or
/// `ClassExpression` (and declarations, for `export default function f() {}`).
fn is_function_like(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "arrow_function"
            | "function_expression"
            | "function"
            | "generator_function"
            | "class"
            | "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
    )
}

/// ESTree drops parentheses: `(() => 1)` is the arrow itself.
fn unwrap_parens(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// Whether the first module-level definition of `name` is a function: ESLint resolves an
/// export list through the module scope and reads the binding's first definition.
fn binding_is_function(root: Node<'_>, name: &str, src: &[u8]) -> bool {
    let mut cursor = root.walk();
    for stmt in root.named_children(&mut cursor) {
        let decl = if stmt.kind() == "export_statement" {
            match stmt.child_by_field_name("declaration") {
                Some(d) => d,
                None => continue,
            }
        } else {
            stmt
        };
        match decl.kind() {
            "lexical_declaration" | "variable_declaration" => {
                let mut c = decl.walk();
                for d in decl.named_children(&mut c) {
                    if d.kind() == "variable_declarator"
                        && d.child_by_field_name("name").is_some_and(|n| text_of(n, src) == name)
                    {
                        return d
                            .child_by_field_name("value")
                            .is_some_and(|v| is_function_like(unwrap_parens(v)));
                    }
                }
            }
            "import_statement" => {
                if imports_name(decl, name, src) {
                    return false;
                }
            }
            _ => {
                if decl
                    .child_by_field_name("name")
                    .is_some_and(|n| text_of(n, src) == name)
                {
                    return FUNCTION_DECLARATIONS.contains(&decl.kind());
                }
            }
        }
    }
    false
}

fn imports_name(import: Node<'_>, name: &str, src: &[u8]) -> bool {
    let mut stack = vec![import];
    while let Some(n) = stack.pop() {
        if n.kind() == "identifier" && text_of(n, src) == name {
            return true;
        }
        let mut c = n.walk();
        stack.extend(n.named_children(&mut c).filter(|k| k.kind() != "string"));
    }
    false
}

fn named_child_of_kind<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    let mut c = node.walk();
    node.named_children(&mut c).find(|n| n.kind() == kind)
}

/// Whether a node has an anonymous `token` child (`type` in `export type { … }`).
fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut c = node.walk();
    node.children(&mut c).any(|n| !n.is_named() && n.kind() == token)
}

fn text_of(node: Node<'_>, src: &[u8]) -> String {
    node.utf8_text(src).unwrap_or_default().to_string()
}

fn span(node: Node<'_>, src: &[u8]) -> Span {
    Span::from_node_in(&node, src)
}
