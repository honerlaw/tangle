//! Extracts imports and module-level definitions from one Python file.

use tangle_core::{Binding, EdgeKind, FileFacts, Import, ImportSpec, Span};
use tree_sitter::{Node, Parser};

/// Node kinds that count as branches for the complexity score.
const BRANCHES: &[&str] = &[
    "if_statement",
    "elif_clause",
    "for_statement",
    "while_statement",
    "except_clause",
    "conditional_expression",
    "case_clause",
    "for_in_clause",
    "if_clause",
];

#[derive(Clone, Copy)]
struct Ctx {
    type_only: bool,
    in_fn: bool,
    /// Directly in the module body (not in a function or class), so names bind module attributes.
    module_level: bool,
}

/// Extract facts from one file. Imports in a stub (`.pyi`) never execute: all are type-only.
pub fn extract(source: &str, stub: bool) -> FileFacts {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_python::LANGUAGE.into())
        .expect("tree-sitter-python grammar is compatible");
    let mut facts = FileFacts::default();
    let Some(tree) = parser.parse(source, None) else {
        return facts;
    };
    let mut w = Walker {
        src: source.as_bytes(),
        facts: &mut facts,
    };
    w.walk(
        tree.root_node(),
        Ctx {
            type_only: stub,
            in_fn: false,
            module_level: true,
        },
    );
    facts.complexity = tangle_core::complexity(tree.root_node(), BRANCHES);
    facts.entry = source.starts_with("#!") || runs_as_script(tree.root_node(), source.as_bytes());
    facts
}

/// A top-level `if __name__ == "__main__":` guard: the file is meant to be run directly.
fn runs_as_script(root: Node<'_>, src: &[u8]) -> bool {
    let mut cursor = root.walk();
    root.named_children(&mut cursor)
        .filter(|n| n.kind() == "if_statement")
        .filter_map(|n| n.child_by_field_name("condition"))
        .any(|c| {
            let text: String = c
                .utf8_text(src)
                .unwrap_or_default()
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .map(|ch| if ch == '\'' { '"' } else { ch })
                .collect();
            text == "__name__==\"__main__\"" || text == "\"__main__\"==__name__"
        })
}

struct Walker<'a> {
    src: &'a [u8],
    facts: &'a mut FileFacts,
}

impl Walker<'_> {
    fn text(&self, node: Node<'_>) -> String {
        node.utf8_text(self.src)
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect()
    }

    fn kind(ctx: Ctx) -> EdgeKind {
        if ctx.type_only {
            EdgeKind::TypeOnly
        } else if ctx.in_fn {
            EdgeKind::Deferred
        } else {
            EdgeKind::Runtime
        }
    }

    fn push(
        &mut self,
        ctx: Ctx,
        module: String,
        level: u32,
        name: Option<String>,
        binding: Option<Binding>,
        node: Node<'_>,
    ) {
        self.facts.imports.push(Import {
            spec: ImportSpec::Dotted { module, level, name },
            kind: Self::kind(ctx),
            span: Span::from_node_in(&node, self.src),
            binding: if ctx.module_level { binding } else { None },
            report_unresolved: true,
            reexport: false,
            side_effect: false,
        });
    }

    fn define(&mut self, ctx: Ctx, name: String) {
        if ctx.module_level {
            self.facts.defined.insert(name);
        }
    }

    /// `if __name__ == "__main__":` — the body runs only when the file is executed as a script.
    fn is_main_guard(&self, condition: Node<'_>) -> bool {
        if condition.kind() != "comparison_operator" {
            return false;
        }
        let t = self.text(condition).replace('\'', "\"");
        t == "__name__==\"__main__\"" || t == "\"__main__\"==__name__"
    }

    fn is_type_checking(&self, condition: Node<'_>) -> bool {
        match condition.kind() {
            "identifier" => self.text(condition) == "TYPE_CHECKING",
            "attribute" => condition
                .child_by_field_name("attribute")
                .is_some_and(|a| self.text(a) == "TYPE_CHECKING"),
            _ => false,
        }
    }

    fn walk(&mut self, node: Node<'_>, ctx: Ctx) {
        match node.kind() {
            "import_statement" => {
                let mut c = node.walk();
                let names: Vec<Node<'_>> = node.children_by_field_name("name", &mut c).collect();
                for n in names {
                    match n.kind() {
                        "aliased_import" => {
                            let Some(path) = n.child_by_field_name("name") else {
                                continue;
                            };
                            let alias = n.child_by_field_name("alias").map(|a| self.text(a));
                            self.push(ctx, self.text(path), 0, None, alias.map(Binding::Name), n);
                        }
                        // `import a.b` binds `a`, which is not a re-export of `a.b`.
                        _ => self.push(ctx, self.text(n), 0, None, None, n),
                    }
                }
                return;
            }
            "import_from_statement" => {
                let Some(module_node) = node.child_by_field_name("module_name") else {
                    return;
                };
                let (module, level) = if module_node.kind() == "relative_import" {
                    let mut c = module_node.walk();
                    let mut level = 0;
                    let mut module = String::new();
                    for part in module_node.named_children(&mut c) {
                        match part.kind() {
                            "import_prefix" => level = self.text(part).chars().filter(|c| *c == '.').count() as u32,
                            "dotted_name" => module = self.text(part),
                            _ => {}
                        }
                    }
                    (module, level)
                } else {
                    (self.text(module_node), 0)
                };
                let mut c = node.walk();
                let names: Vec<Node<'_>> = node.children_by_field_name("name", &mut c).collect();
                if names.is_empty() {
                    let mut c = node.walk();
                    if let Some(w) = node.named_children(&mut c).find(|n| n.kind() == "wildcard_import") {
                        self.push(ctx, module, level, Some("*".into()), Some(Binding::Glob), w);
                    }
                    return;
                }
                for n in names {
                    let (imported, bound) = match n.kind() {
                        "aliased_import" => {
                            let Some(path) = n.child_by_field_name("name") else {
                                continue;
                            };
                            let alias = n.child_by_field_name("alias").map(|a| self.text(a));
                            let imported = self.text(path);
                            let bound = alias.unwrap_or_else(|| imported.clone());
                            (imported, bound)
                        }
                        _ => {
                            let t = self.text(n);
                            (t.clone(), t)
                        }
                    };
                    self.push(
                        ctx,
                        module.clone(),
                        level,
                        Some(imported),
                        Some(Binding::Name(bound)),
                        n,
                    );
                }
                return;
            }
            "future_import_statement" => return,
            "function_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let n = self.text(name);
                    self.define(ctx, n);
                }
                if let Some(body) = node.child_by_field_name("body") {
                    self.walk(
                        body,
                        Ctx {
                            in_fn: true,
                            module_level: false,
                            ..ctx
                        },
                    );
                }
                return;
            }
            "class_definition" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let n = self.text(name);
                    self.define(ctx, n);
                }
                if let Some(body) = node.child_by_field_name("body") {
                    self.walk(
                        body,
                        Ctx {
                            module_level: false,
                            ..ctx
                        },
                    );
                }
                return;
            }
            "if_statement" => {
                let condition = node.child_by_field_name("condition");
                let type_checking = condition.is_some_and(|c| self.is_type_checking(c));
                let main_guard = condition.is_some_and(|c| self.is_main_guard(c));
                if let Some(body) = node.child_by_field_name("consequence") {
                    self.walk(
                        body,
                        Ctx {
                            type_only: ctx.type_only || type_checking,
                            in_fn: ctx.in_fn || main_guard,
                            module_level: ctx.module_level && !main_guard,
                        },
                    );
                }
                let mut c = node.walk();
                let alternatives: Vec<Node<'_>> = node.children_by_field_name("alternative", &mut c).collect();
                for alt in alternatives {
                    self.walk(alt, ctx);
                }
                return;
            }
            "assignment" => {
                if let Some(left) = node.child_by_field_name("left") {
                    self.targets(ctx, left);
                }
            }
            "type_alias_statement" => {
                if let Some(left) = node.child_by_field_name("left") {
                    let n = self.text(left);
                    self.define(ctx, n);
                }
            }
            _ => {}
        }
        let mut c = node.walk();
        let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
        for child in children {
            self.walk(child, ctx);
        }
    }

    fn targets(&mut self, ctx: Ctx, node: Node<'_>) {
        match node.kind() {
            "identifier" => {
                let n = self.text(node);
                self.define(ctx, n);
            }
            "pattern_list" | "tuple_pattern" | "list_pattern" => {
                let mut c = node.walk();
                let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
                for child in children {
                    self.targets(ctx, child);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (String, u32, Option<String>, EdgeKind, Option<Binding>);

    fn imports(src: &str) -> Vec<Row> {
        extract(src, false)
            .imports
            .into_iter()
            .map(|i| match i.spec {
                ImportSpec::Dotted { module, level, name } => (module, level, name, i.kind, i.binding),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn classifies_imports() {
        use EdgeKind::*;
        let src = "\
from __future__ import annotations
import os, a.b as ab
from .x import Y as Z
from .. import sibling
from pkg.mod import *
from typing import TYPE_CHECKING
if TYPE_CHECKING:
    from .types import T
else:
    from .runtime import R
def f():
    from .lazy import L
class C:
    import inside_class
";
        let got = imports(src);
        let n = |s: &str| Some(s.to_string());
        let b = |s: &str| Some(Binding::Name(s.to_string()));
        assert_eq!(
            got,
            vec![
                ("os".into(), 0, None, Runtime, None),
                ("a.b".into(), 0, None, Runtime, b("ab")),
                ("x".into(), 1, n("Y"), Runtime, b("Z")),
                ("".into(), 2, n("sibling"), Runtime, b("sibling")),
                ("pkg.mod".into(), 0, n("*"), Runtime, Some(Binding::Glob)),
                ("typing".into(), 0, n("TYPE_CHECKING"), Runtime, b("TYPE_CHECKING")),
                ("types".into(), 1, n("T"), TypeOnly, b("T")),
                ("runtime".into(), 1, n("R"), Runtime, b("R")),
                ("lazy".into(), 1, n("L"), Deferred, None),
                ("inside_class".into(), 0, None, Runtime, None),
            ]
        );
    }

    #[test]
    fn stubs_and_main_guards() {
        let stub = extract("from pkg import helpers\n", true);
        assert_eq!(stub.imports[0].kind, EdgeKind::TypeOnly);
        let script = extract("import a\nif __name__ == '__main__':\n    import b\n", false);
        let kinds: Vec<EdgeKind> = script.imports.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, [EdgeKind::Runtime, EdgeKind::Deferred]);
        assert_eq!(script.imports[1].binding, None);
    }

    #[test]
    fn module_level_definitions() {
        let facts = extract("A = 1\nb, (c, d) = 1, (2, 3)\ndef f(): x = 1\nclass K: y = 2\n", false);
        let defined: Vec<&str> = facts.defined.iter().map(String::as_str).collect();
        assert_eq!(defined, ["A", "K", "b", "c", "d", "f"]);
    }

    #[test]
    fn elif_chains_score_flat() {
        let chain = "if a:\n    pass\nelif b:\n    pass\nelif c:\n    pass\nelse:\n    pass\n";
        assert_eq!(super::extract(chain, false).complexity, 3);
    }
}
