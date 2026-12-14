//! Extracts `mod` declarations, `use` imports, code paths and item definitions
//! from one Rust source file.

use tangle_core::{Binding, EdgeKind, FileFacts, Import, ImportSpec, Span};
use tree_sitter::{Node, Parser};

/// An out-of-line `mod name;` declaration.
#[derive(Debug, Clone)]
pub struct ModDecl {
    pub name: String,
    /// Inline modules enclosing the declaration within this file.
    pub context: Vec<String>,
    /// Directory components for those inline modules (their name, or their `#[path]`).
    pub dir: Vec<String>,
    /// `#[path = "..."]` override.
    pub path_attr: Option<String>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub facts: FileFacts,
    pub mods: Vec<ModDecl>,
    /// Paths (relative to the file's module) of inline `mod name { ... }` blocks.
    pub inline_mods: Vec<Vec<String>>,
}

pub fn parse(source: &str) -> Parsed {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("tree-sitter-rust grammar is compatible");
    let mut parsed = Parsed::default();
    let Some(tree) = parser.parse(source, None) else {
        return parsed;
    };
    let mut walker = Walker {
        src: source.as_bytes(),
        out: &mut parsed,
        ctx: Vec::new(),
        dir: Vec::new(),
    };
    walker.items(tree.root_node(), false);
    parsed.facts.complexity = tangle_core::complexity(tree.root_node(), BRANCHES);
    parsed
}

struct Walker<'a> {
    src: &'a [u8],
    out: &'a mut Parsed,
    ctx: Vec<String>,
    dir: Vec<String>,
}

fn is_comment(node: Node<'_>) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

/// Node kinds that count as branches for the complexity score.
const BRANCHES: &[&str] = &[
    "if_expression",
    "match_arm",
    "for_expression",
    "while_expression",
    "loop_expression",
];

const ITEM_KINDS: &[&str] = &[
    "function_item",
    "function_signature_item",
    "struct_item",
    "enum_item",
    "union_item",
    "trait_item",
    "type_item",
    "const_item",
    "static_item",
    "macro_definition",
];

impl Walker<'_> {
    fn text(&self, node: Node<'_>) -> String {
        node.utf8_text(self.src).unwrap_or_default().to_string()
    }

    /// Visit a list of items (`source_file` or a `declaration_list`).
    fn items(&mut self, list: Node<'_>, in_fn: bool) {
        let mut attrs: Vec<Node<'_>> = Vec::new();
        let mut cursor = list.walk();
        for child in list.named_children(&mut cursor) {
            if is_comment(child) {
                continue; // doc comments may sit between an attribute and its item
            }
            if child.kind() == "attribute_item" {
                attrs.push(child);
                continue;
            }
            self.item(child, &attrs, in_fn);
            attrs.clear();
        }
    }

    fn item(&mut self, node: Node<'_>, attrs: &[Node<'_>], in_fn: bool) {
        match node.kind() {
            "mod_item" => {
                let Some(name) = node.child_by_field_name("name").map(|n| self.text(n)) else {
                    return;
                };
                if !in_fn {
                    self.out.facts.defined.insert(name.clone());
                }
                let path_attr = attrs.iter().find_map(|a| self.path_attr(*a));
                match node.child_by_field_name("body") {
                    Some(body) => {
                        self.dir.push(path_attr.unwrap_or_else(|| name.clone()));
                        self.ctx.push(name);
                        self.out.inline_mods.push(self.ctx.clone());
                        self.items(body, false);
                        self.ctx.pop();
                        self.dir.pop();
                    }
                    None => {
                        self.out.mods.push(ModDecl {
                            name,
                            context: self.ctx.clone(),
                            dir: self.dir.clone(),
                            path_attr,
                        });
                    }
                }
            }
            "use_declaration" => {
                if let Some(arg) = node.child_by_field_name("argument") {
                    let mut expanded = Vec::new();
                    self.expand(arg, Vec::new(), &mut expanded);
                    for (segments, binding, span_node) in expanded {
                        self.out.facts.imports.push(Import {
                            spec: ImportSpec::Path {
                                segments,
                                context: self.ctx.clone(),
                            },
                            kind: EdgeKind::Runtime,
                            span: Span::from_node_in(&span_node, self.src),
                            binding: if in_fn { None } else { binding },
                            report_unresolved: true,
                            reexport: false,
                            side_effect: false,
                        });
                    }
                }
            }
            kind => {
                if !in_fn
                    && ITEM_KINDS.contains(&kind)
                    && let Some(name) = node.child_by_field_name("name")
                {
                    self.out.facts.defined.insert(self.text(name));
                }
                self.code(node);
            }
        }
    }

    /// `#[path = "foo.rs"]` → `foo.rs`.
    fn path_attr(&self, attr: Node<'_>) -> Option<String> {
        let text = self.text(attr);
        let inner = text.trim().strip_prefix("#[")?.strip_suffix(']')?.trim();
        let value = inner.strip_prefix("path")?.trim_start().strip_prefix('=')?.trim();
        Some(value.trim_matches('"').to_string())
    }

    /// Walk code looking for nested items, `use` declarations and qualified paths.
    fn code(&mut self, node: Node<'_>) {
        match node.kind() {
            "attribute_item" | "inner_attribute_item" | "visibility_modifier" => return,
            "token_tree" => {
                self.token_paths(node);
                return;
            }
            "declaration_list" | "block" => {
                // Items nested in blocks/impls: treat as code context, but still find `use`/`mod`.
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                let mut attrs = Vec::new();
                for child in children {
                    if is_comment(child) {
                        continue;
                    }
                    if child.kind() == "attribute_item" {
                        attrs.push(child);
                        continue;
                    }
                    if matches!(child.kind(), "use_declaration" | "mod_item") {
                        self.item(child, &attrs, true);
                    } else {
                        self.code(child);
                    }
                    attrs.clear();
                }
                return;
            }
            "scoped_identifier" | "scoped_type_identifier" => {
                let flattened = self.flatten(node);
                if let Some(segments) = flattened.clone()
                    && segments.len() >= 2
                    && segments[0] != "Self"
                {
                    self.out.facts.imports.push(Import {
                        spec: ImportSpec::Path {
                            segments,
                            context: self.ctx.clone(),
                        },
                        kind: EdgeKind::Runtime,
                        span: Span::from_node_in(&node, self.src),
                        binding: None,
                        report_unresolved: false,
                        reexport: false,
                        side_effect: false,
                    });
                }
                // The prefix was captured as part of this path; still visit what it nests
                // (turbofish/generic arguments). An unflattenable prefix (`<T as Tr>::f`) is
                // ordinary code.
                if let Some(path) = node.child_by_field_name("path") {
                    if flattened.is_some() {
                        self.prefix(path);
                    } else {
                        self.code(path);
                    }
                }
                return;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.named_children(&mut cursor).collect();
        for child in children {
            self.code(child);
        }
    }

    /// Visit the nested, non-path parts of an already-captured path prefix.
    fn prefix(&mut self, node: Node<'_>) {
        let path_field = match node.kind() {
            "scoped_identifier" | "scoped_type_identifier" => "path",
            "generic_type" | "generic_type_with_turbofish" => "type",
            _ => return,
        };
        let inner = node.child_by_field_name(path_field).map(|p| p.id());
        let name = node.child_by_field_name("name").map(|n| n.id());
        let mut cursor = node.walk();
        let children: Vec<_> = node.named_children(&mut cursor).collect();
        for child in children {
            if Some(child.id()) == inner {
                self.prefix(child);
            } else if Some(child.id()) != name {
                self.code(child);
            }
        }
    }

    /// Macro arguments are unparsed token trees; recover `a::b::c` token runs from them
    /// as speculative paths (they only become edges when they resolve to a module).
    fn token_paths(&mut self, tree: Node<'_>) {
        let mut segs: Vec<String> = Vec::new();
        let mut start: Option<Node<'_>> = None;
        let mut after_sep = false;
        let mut cursor = tree.walk();
        let children: Vec<_> = tree.children(&mut cursor).collect();
        for tok in children {
            match tok.kind() {
                "identifier" | "crate" | "self" | "super" => {
                    if after_sep && !segs.is_empty() {
                        segs.push(self.text(tok));
                    } else {
                        self.flush_token_path(&mut segs, start);
                        segs = vec![self.text(tok)];
                        start = Some(tok);
                    }
                    after_sep = false;
                }
                "::" => after_sep = true,
                _ => {
                    self.flush_token_path(&mut segs, start);
                    after_sep = false;
                    if tok.kind() == "token_tree" {
                        self.token_paths(tok);
                    }
                }
            }
        }
        self.flush_token_path(&mut segs, start);
    }

    fn flush_token_path(&mut self, segs: &mut Vec<String>, start: Option<Node<'_>>) {
        let taken = std::mem::take(segs);
        if taken.len() >= 2
            && taken[0] != "Self"
            && let Some(node) = start
        {
            self.out.facts.imports.push(Import {
                spec: ImportSpec::Path {
                    segments: taken,
                    context: self.ctx.clone(),
                },
                kind: EdgeKind::Runtime,
                span: Span::from_node_in(&node, self.src),
                binding: None,
                report_unresolved: false,
                reexport: false,
                side_effect: false,
            });
        }
    }

    /// Flatten a path node into segments; `None` for paths tangle cannot follow.
    fn flatten(&self, node: Node<'_>) -> Option<Vec<String>> {
        match node.kind() {
            "identifier" | "type_identifier" | "crate" | "self" | "super" | "metavariable" => {
                Some(vec![self.text(node)])
            }
            "scoped_identifier" | "scoped_type_identifier" => {
                let mut segs = match node.child_by_field_name("path") {
                    Some(p) => self.flatten(p)?,
                    None => Vec::new(),
                };
                segs.push(self.text(node.child_by_field_name("name")?));
                Some(segs)
            }
            "generic_type" | "generic_type_with_turbofish" => self.flatten(node.child_by_field_name("type")?),
            _ => None,
        }
    }

    /// Expand a use tree into (path, binding, node-for-span) triples.
    fn expand<'t>(&self, node: Node<'t>, prefix: Vec<String>, out: &mut Vec<(Vec<String>, Option<Binding>, Node<'t>)>) {
        match node.kind() {
            "self" if !prefix.is_empty() => {
                let name = prefix.last().cloned().map(Binding::Name);
                out.push((prefix, name, node));
            }
            "identifier" | "crate" | "self" | "super" | "metavariable" | "scoped_identifier" => {
                if let Some(segs) = self.flatten(node) {
                    let mut full = prefix;
                    full.extend(segs);
                    let binding = full.last().cloned().map(Binding::Name);
                    out.push((full, binding, node));
                }
            }
            "use_as_clause" => {
                let Some(path) = node.child_by_field_name("path").and_then(|p| self.flatten(p)) else {
                    return;
                };
                let mut full = prefix;
                full.extend(path);
                if full.last().is_some_and(|s| s == "self") {
                    full.pop();
                }
                let alias = node.child_by_field_name("alias").map(|a| self.text(a));
                let binding = alias.filter(|a| a != "_").map(Binding::Name);
                out.push((full, binding, node));
            }
            "use_wildcard" => {
                let mut full = prefix;
                let mut cursor = node.walk();
                if let Some(path) = node.named_children(&mut cursor).next()
                    && let Some(segs) = self.flatten(path)
                {
                    full.extend(segs);
                }
                if !full.is_empty() {
                    out.push((full, Some(Binding::Glob), node));
                }
            }
            "scoped_use_list" => {
                let mut base = prefix;
                if let Some(path) = node.child_by_field_name("path") {
                    match self.flatten(path) {
                        Some(segs) => base.extend(segs),
                        None => return,
                    }
                }
                if let Some(list) = node.child_by_field_name("list") {
                    self.expand(list, base, out);
                }
            }
            "use_list" => {
                let mut cursor = node.walk();
                let children: Vec<_> = node.named_children(&mut cursor).collect();
                for child in children {
                    self.expand(child, prefix.clone(), out);
                }
            }
            _ => {}
        }
    }
}
