//! Which names in a file are bound to `react-native`: imports, a top-level destructured
//! `require('react-native')`, and a top-level destructuring of a namespace bound to it.

use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub const MODULE: &str = "react-native";

/// The file's names bound to `react-native`.
#[derive(Debug, Default)]
pub struct Bindings {
    /// Local name → the export it names (`P` → `Pressable`).
    named: BTreeMap<String, String>,
    /// Names bound to the whole module (`import * as RN`, `import RN`, `const RN = require(…)`).
    modules: BTreeSet<String>,
}

impl Bindings {
    pub fn read(root: Node<'_>, src: &[u8]) -> Bindings {
        let mut b = Bindings::default();
        let mut cursor = root.walk();
        for stmt in root.named_children(&mut cursor) {
            match stmt.kind() {
                "import_statement" => b.import(stmt, src),
                "lexical_declaration" | "variable_declaration" => {
                    let mut c = stmt.walk();
                    for decl in stmt
                        .named_children(&mut c)
                        .filter(|d| d.kind() == "variable_declarator")
                    {
                        b.declarator(decl, src);
                    }
                }
                _ => {}
            }
        }
        b
    }

    /// The `react-native` export an element name refers to (`Animated.Image` for `<Animated.Image>`
    /// with `Animated` imported, `Image` for `<RN.Image>`), or `None` when its root is not bound.
    pub fn export(&self, name: &str) -> Option<String> {
        let (root, rest) = match name.split_once('.') {
            Some((r, rest)) => (r, Some(rest)),
            None => (name, None),
        };
        if let Some(export) = self.named.get(root) {
            return Some(match rest {
                Some(rest) => format!("{export}.{rest}"),
                None => export.clone(),
            });
        }
        if self.modules.contains(root) {
            return rest.map(str::to_string);
        }
        None
    }

    fn import(&mut self, stmt: Node<'_>, src: &[u8]) {
        let from = stmt.child_by_field_name("source").map(|s| unquote(text(s, src)));
        if from.as_deref() != Some(MODULE) || text(stmt, src).starts_with("import type") {
            return;
        }
        let mut cursor = stmt.walk();
        let Some(clause) = stmt.named_children(&mut cursor).find(|n| n.kind() == "import_clause") else {
            return;
        };
        let mut c = clause.walk();
        for part in clause.named_children(&mut c) {
            match part.kind() {
                "identifier" => {
                    self.modules.insert(text(part, src).to_string());
                }
                "namespace_import" => {
                    if let Some(id) = part.named_child(0) {
                        self.modules.insert(text(id, src).to_string());
                    }
                }
                "named_imports" => self.specifiers(part, src),
                _ => {}
            }
        }
    }

    fn specifiers(&mut self, named: Node<'_>, src: &[u8]) {
        let mut cursor = named.walk();
        for spec in named
            .named_children(&mut cursor)
            .filter(|s| s.kind() == "import_specifier")
        {
            if text(spec, src).starts_with("type ") {
                continue;
            }
            let Some(name) = spec.child_by_field_name("name") else {
                continue;
            };
            let local = spec.child_by_field_name("alias").unwrap_or(name);
            self.named
                .insert(text(local, src).to_string(), unquote(text(name, src)));
        }
    }

    /// `const RN = require('react-native')`, `const { A, B: C } = require('react-native')`, and
    /// `const { A } = RN` where `RN` is bound to the module.
    fn declarator(&mut self, decl: Node<'_>, src: &[u8]) {
        let (Some(name), Some(value)) = (decl.child_by_field_name("name"), decl.child_by_field_name("value")) else {
            return;
        };
        let whole = is_require(value, src) || (value.kind() == "identifier" && self.modules.contains(text(value, src)));
        if !whole {
            return;
        }
        match name.kind() {
            "identifier" => {
                self.modules.insert(text(name, src).to_string());
            }
            "object_pattern" => self.pattern(name, src),
            _ => {}
        }
    }

    fn pattern(&mut self, pattern: Node<'_>, src: &[u8]) {
        let mut cursor = pattern.walk();
        for prop in pattern.named_children(&mut cursor) {
            match prop.kind() {
                "shorthand_property_identifier_pattern" => {
                    let n = text(prop, src).to_string();
                    self.named.insert(n.clone(), n);
                }
                "pair_pattern" => {
                    let (Some(key), Some(value)) = (prop.child_by_field_name("key"), prop.child_by_field_name("value"))
                    else {
                        continue;
                    };
                    if value.kind() == "identifier" {
                        self.named.insert(text(value, src).to_string(), unquote(text(key, src)));
                    }
                }
                _ => {}
            }
        }
    }
}

/// `require('react-native')`.
fn is_require(value: Node<'_>, src: &[u8]) -> bool {
    if value.kind() != "call_expression" {
        return false;
    }
    let callee = value.child_by_field_name("function").map(|f| text(f, src));
    let arg = value
        .child_by_field_name("arguments")
        .and_then(|a| a.named_child(0))
        .filter(|a| a.kind() == "string")
        .map(|a| unquote(text(a, src)));
    callee == Some("require") && arg.as_deref() == Some(MODULE)
}

fn text<'s>(node: Node<'_>, src: &'s [u8]) -> &'s str {
    node.utf8_text(src).unwrap_or("")
}

fn unquote(s: &str) -> String {
    s.trim_matches(|c| c == '\'' || c == '"').to_string()
}
