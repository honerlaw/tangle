//! Extracts imports, re-exports and top-level definitions from one TypeScript/JavaScript file.

use crate::tsconfig::Elision;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use tangle_core::{Binding, EdgeKind, ExportDecl, FileFacts, Import, ImportSpec, Span};
use tree_sitter::{Node, Parser};

/// Which grammar parses a file, and how its imports are emitted.
#[derive(Debug, Clone, Copy, Default)]
pub struct Dialect {
    pub tsx: bool,
    /// TypeScript sources elide imports used only as types; JavaScript never does.
    pub typescript: bool,
    /// A declaration file (`.d.ts`) never runs: every edge from it is type-only.
    pub declaration: bool,
    pub elision: Elision,
}

impl Dialect {
    pub fn for_extension(ext: &str) -> Dialect {
        let (tsx, typescript) = match ext {
            "ts" | "mts" | "cts" => (false, true),
            "tsx" => (true, true),
            _ => (true, false),
        };
        Dialect {
            tsx,
            typescript,
            ..Dialect::default()
        }
    }

    pub fn for_path(path: &Path, elision: Elision) -> Dialect {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("ts");
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        Dialect {
            declaration: [".d.ts", ".d.mts", ".d.cts"].iter().any(|d| name.ends_with(d)),
            elision,
            ..Dialect::for_extension(ext)
        }
    }
}

/// An import before its edge kind is settled.
struct Raw {
    specifier: String,
    symbol: Option<String>,
    /// Local name bound by the import, used to infer type-only usage and re-exports.
    local: Option<String>,
    /// Kind fixed by syntax (`import type`, re-exports, side-effect imports).
    kind: Option<EdgeKind>,
    binding: Option<Binding>,
    span: Span,
    /// `import './x'`: runs the module, uses none of its exports.
    side_effect: bool,
}

/// How a local name is used in the file.
#[derive(Default, Clone, Copy)]
struct Usage {
    value: bool,
    ty: bool,
}

/// Node kinds whose subtree is a type: identifiers inside them are type references.
const TYPE_CONTEXTS: &[&str] = &[
    "type_annotation",
    "opting_type_annotation",
    "omitting_type_annotation",
    "asserts_annotation",
    "type_predicate_annotation",
    "type_arguments",
    "type_parameters",
    "type_alias_declaration",
    "interface_declaration",
    "implements_clause",
    "extends_type_clause",
    "type_query",
    "nested_type_identifier",
    "generic_type",
    "union_type",
    "intersection_type",
    "array_type",
    "tuple_type",
    "object_type",
    "function_type",
    "constructor_type",
    "conditional_type",
    "index_type_query",
    "lookup_type",
    "parenthesized_type",
    "readonly_type",
    "literal_type",
    "template_literal_type",
    "infer_type",
    "mapped_type_clause",
];

/// Node kinds that count as branches for the complexity score.
const BRANCHES: &[&str] = &[
    "if_statement",
    "for_statement",
    "for_in_statement",
    "while_statement",
    "do_statement",
    "switch_case",
    "catch_clause",
    "ternary_expression",
];

/// Expression kinds whose last named child is a type (`x as T`, `x satisfies T`, `<T>x`).
const TYPE_TAIL: &[&str] = &["as_expression", "satisfies_expression"];

const FUNCTION_KINDS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "function_expression",
    "function",
    "generator_function",
    "arrow_function",
    "method_definition",
];

pub fn extract(source: &str, dialect: Dialect) -> FileFacts {
    let mut parser = Parser::new();
    let language: tree_sitter::Language = if dialect.tsx {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    };
    parser
        .set_language(&language)
        .expect("tree-sitter-typescript grammar is compatible");
    let Some(tree) = parser.parse(source, None) else {
        return FileFacts::default();
    };
    let mut x = Extractor {
        src: source.as_bytes(),
        raws: Vec::new(),
        defined: BTreeSet::new(),
        exported: HashMap::new(),
        exports: Vec::new(),
        clause_exports: Vec::new(),
        usage: HashMap::new(),
        default_local: None,
        decorated: false,
        loads: Vec::new(),
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    let statements: Vec<Node<'_>> = root.named_children(&mut cursor).collect();
    for stmt in &statements {
        x.statement(*stmt);
    }
    x.scan(root, false, false);
    let mut facts = x.finish(dialect);
    facts.complexity = tangle_core::complexity(root, BRANCHES);
    // A `#!` line: run by name.
    facts.entry =
        source.starts_with("#!") || facts.exports.iter().all(|e| e.type_only) && declares_ambient(&statements);
    facts
}

/// The file is there for the compiler, which loads it through `include`: it adds to the global
/// scope or to another module (`declare global`, `declare module "x"`), or it is a script of
/// nothing but types, whose names are global.
fn declares_ambient(statements: &[Node<'_>]) -> bool {
    let augments = |s: &Node<'_>| {
        let mut c = s.walk();
        s.kind() == "ambient_declaration"
            && s.children(&mut c).any(|n| {
                n.kind() == "global"
                    || (n.kind() == "module" && n.child_by_field_name("name").is_some_and(|m| m.kind() == "string"))
            })
    };
    let types = |s: &&Node<'_>| {
        matches!(
            s.kind(),
            "ambient_declaration" | "interface_declaration" | "type_alias_declaration"
        )
    };
    let code: Vec<&Node<'_>> = statements.iter().filter(|s| s.kind() != "comment").collect();
    code.iter().any(|s| augments(s)) || (!code.is_empty() && code.iter().all(types))
}

struct Extractor<'s> {
    src: &'s [u8],
    raws: Vec<Raw>,
    defined: BTreeSet<String>,
    /// Local name → names it is exported under (`export { a as b }`), and whether that export is type-only.
    exported: HashMap<String, Vec<(String, bool)>>,
    /// Names exported from this file's own declarations (`export function a`, `export default`).
    exports: Vec<ExportDecl>,
    /// `export { local as alias }` without `from`: an export of this file's own only when
    /// `local` is not an import (settled in `finish`).
    clause_exports: Vec<(String, ExportDecl)>,
    usage: HashMap<String, Usage>,
    /// `export default <identifier>`, and where it is written.
    default_local: Option<(String, Span)>,
    /// The file uses decorators (relevant under `emitDecoratorMetadata`).
    decorated: bool,
    /// Paths in `new URL('./x', import.meta.url)`, whatever the base is called.
    loads: Vec<String>,
}

impl Extractor<'_> {
    fn text(&self, node: Node<'_>) -> String {
        node.utf8_text(self.src).unwrap_or_default().to_string()
    }

    fn span(&self, node: Node<'_>) -> Span {
        Span::from_node_in(&node, self.src)
    }

    /// Text of a string literal node, without quotes.
    fn string(&self, node: Node<'_>) -> Option<String> {
        if node.kind() != "string" {
            return None;
        }
        let mut cursor = node.walk();
        let fragment = node.named_children(&mut cursor).find(|c| c.kind() == "string_fragment");
        fragment.map(|f| self.text(f)).filter(|s| !s.is_empty())
    }

    /// A specifier name, which may be an identifier or a string (`import { "a-b" as c }`).
    fn name(&self, node: Node<'_>) -> String {
        self.string(node).unwrap_or_else(|| self.text(node))
    }

    fn has_child(node: Node<'_>, kind: &str) -> bool {
        let mut cursor = node.walk();
        node.children(&mut cursor).any(|c| c.kind() == kind)
    }

    fn statement(&mut self, stmt: Node<'_>) {
        match stmt.kind() {
            "import_statement" => self.import_statement(stmt),
            "export_statement" => self.export_statement(stmt),
            _ => self.declaration(stmt),
        }
    }

    fn import_statement(&mut self, stmt: Node<'_>) {
        let type_only = Self::has_child(stmt, "type");
        let explicit = type_only.then_some(EdgeKind::TypeOnly);
        let mut cursor = stmt.walk();
        let children: Vec<Node<'_>> = stmt.named_children(&mut cursor).collect();
        if let Some(req) = children.iter().find(|c| c.kind() == "import_require_clause") {
            let Some(source) = req.child_by_field_name("source").and_then(|s| self.string(s)) else {
                return;
            };
            let mut c = req.walk();
            let local = req
                .named_children(&mut c)
                .find(|n| n.kind() == "identifier")
                .map(|n| self.text(n));
            self.raws.push(Raw {
                specifier: source,
                symbol: None,
                local,
                kind: explicit,
                binding: None,
                span: self.span(*req),
                side_effect: false,
            });
            return;
        }
        let Some(source_node) = stmt.child_by_field_name("source") else {
            return;
        };
        let Some(source) = self.string(source_node) else {
            return;
        };
        let Some(clause) = children.iter().find(|c| c.kind() == "import_clause") else {
            // `import './polyfill'` runs the module.
            self.raws.push(Raw {
                specifier: source,
                symbol: None,
                local: None,
                kind: Some(EdgeKind::Runtime),
                binding: None,
                span: self.span(source_node),
                side_effect: true,
            });
            return;
        };
        let mut c = clause.walk();
        let parts: Vec<Node<'_>> = clause.named_children(&mut c).collect();
        for part in parts {
            match part.kind() {
                "identifier" => self.raws.push(Raw {
                    specifier: source.clone(),
                    symbol: Some("default".into()),
                    local: Some(self.text(part)),
                    kind: explicit,
                    binding: None,
                    span: self.span(part),
                    side_effect: false,
                }),
                "namespace_import" => {
                    let mut nc = part.walk();
                    let local = part.named_children(&mut nc).find(|n| n.kind() == "identifier");
                    self.raws.push(Raw {
                        specifier: source.clone(),
                        symbol: None,
                        local: local.map(|l| self.text(l)),
                        kind: explicit,
                        binding: None,
                        span: self.span(part),
                        side_effect: false,
                    });
                }
                "named_imports" => {
                    let mut sc = part.walk();
                    let specs: Vec<Node<'_>> = part
                        .named_children(&mut sc)
                        .filter(|s| s.kind() == "import_specifier")
                        .collect();
                    for spec in specs {
                        let Some(name) = spec.child_by_field_name("name").map(|n| self.name(n)) else {
                            continue;
                        };
                        let local = spec
                            .child_by_field_name("alias")
                            .map(|a| self.text(a))
                            .unwrap_or_else(|| name.clone());
                        let kind = if Self::has_child(spec, "type") {
                            Some(EdgeKind::TypeOnly)
                        } else {
                            explicit
                        };
                        self.raws.push(Raw {
                            specifier: source.clone(),
                            symbol: Some(name),
                            local: Some(local),
                            kind,
                            binding: None,
                            span: self.span(spec),
                            side_effect: false,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn export_statement(&mut self, stmt: Node<'_>) {
        // `export type * from` parses without a `type` child in tree-sitter-typescript 0.23.
        let type_only = Self::has_child(stmt, "type") || {
            let t = self.text(stmt);
            let rest = t.strip_prefix("export").unwrap_or("").trim_start();
            rest.strip_prefix("type")
                .is_some_and(|r| r.starts_with(|c: char| c.is_whitespace() || c == '*' || c == '{'))
        };
        let is_default = Self::has_child(stmt, "default");
        let mut cursor = stmt.walk();
        let children: Vec<Node<'_>> = stmt.named_children(&mut cursor).collect();
        let source = stmt.child_by_field_name("source");

        if let Some(source_node) = source {
            self.reexport_from(stmt, source_node, &children, type_only);
            return;
        }

        if let Some(decl) = stmt.child_by_field_name("declaration") {
            self.declaration(decl);
            if is_default {
                self.defined.insert("default".into());
                self.export_default(stmt);
            } else {
                let mut names = Vec::new();
                self.declared(decl, &mut names);
                self.exports.extend(names);
            }
            return;
        }
        for child in children.iter().filter(|c| c.kind() == "export_clause") {
            self.local_export_clause(*child, type_only);
        }
        if is_default {
            self.export_default_value(stmt);
        }
    }

    /// Re-export from another module: `export { a as b } from`, `export * from`, `export * as ns from`.
    fn reexport_from(&mut self, stmt: Node<'_>, source_node: Node<'_>, children: &[Node<'_>], type_only: bool) {
        let Some(spec) = self.string(source_node) else {
            return;
        };
        let base_kind = if type_only {
            EdgeKind::TypeOnly
        } else {
            EdgeKind::Runtime
        };
        let mut any = false;
        for child in children {
            match child.kind() {
                "export_clause" => any |= self.reexport_clause(*child, &spec, base_kind),
                "namespace_export" => {
                    let mut c = child.walk();
                    let alias = child
                        .named_children(&mut c)
                        .find(|n| n.kind() != "*")
                        .map(|n| self.name(n));
                    self.raws.push(Raw {
                        specifier: spec.clone(),
                        symbol: None,
                        local: None,
                        kind: Some(base_kind),
                        binding: alias.map(Binding::Name),
                        span: self.span(*child),
                        side_effect: false,
                    });
                    any = true;
                }
                _ => {}
            }
        }
        if !any && Self::has_child(stmt, "*") {
            self.raws.push(Raw {
                specifier: spec,
                symbol: None,
                local: None,
                kind: Some(base_kind),
                binding: Some(Binding::Glob),
                span: self.span(source_node),
                side_effect: false,
            });
        }
    }

    /// The names of `export { a as b } from`; whether there were any.
    fn reexport_clause(&mut self, clause: Node<'_>, spec: &str, base_kind: EdgeKind) -> bool {
        let mut c = clause.walk();
        let specs: Vec<Node<'_>> = clause
            .named_children(&mut c)
            .filter(|s| s.kind() == "export_specifier")
            .collect();
        let mut any = false;
        for s in specs {
            let Some(name) = s.child_by_field_name("name").map(|n| self.name(n)) else {
                continue;
            };
            let alias = s
                .child_by_field_name("alias")
                .map(|a| self.name(a))
                .unwrap_or_else(|| name.clone());
            let kind = if Self::has_child(s, "type") {
                EdgeKind::TypeOnly
            } else {
                base_kind
            };
            self.raws.push(Raw {
                specifier: spec.to_string(),
                symbol: Some(name),
                local: None,
                kind: Some(kind),
                binding: Some(Binding::Name(alias)),
                span: self.span(s),
                side_effect: false,
            });
            any = true;
        }
        any
    }

    /// `export { local as alias }` without `from`.
    fn local_export_clause(&mut self, clause: Node<'_>, type_only: bool) {
        let mut c = clause.walk();
        let specs: Vec<Node<'_>> = clause
            .named_children(&mut c)
            .filter(|s| s.kind() == "export_specifier")
            .collect();
        for s in specs {
            let Some(local) = s.child_by_field_name("name").map(|n| self.name(n)) else {
                continue;
            };
            let alias_node = s.child_by_field_name("alias");
            let alias = alias_node.map(|a| self.name(a)).unwrap_or_else(|| local.clone());
            let ty = type_only || Self::has_child(s, "type");
            let decl = ExportDecl {
                name: alias.clone(),
                type_only: ty,
                span: self.span(alias_node.or_else(|| s.child_by_field_name("name")).unwrap_or(s)),
                uses: Vec::new(),
            };
            self.clause_exports.push((local.clone(), decl));
            self.exported.entry(local).or_default().push((alias, ty));
        }
    }

    /// `export default <value>`: an identifier is settled in `finish`, anything else defines it here.
    fn export_default_value(&mut self, stmt: Node<'_>) {
        match stmt.child_by_field_name("value") {
            Some(v) if v.kind() == "identifier" => self.default_local = Some((self.text(v), self.default_span(stmt))),
            Some(v) => {
                self.declaration(v);
                self.defined.insert("default".into());
                self.export_default(stmt);
            }
            None => {
                self.defined.insert("default".into());
                self.export_default(stmt);
            }
        }
    }

    /// Where `export default` is written: its `default` keyword.
    fn default_span(&self, stmt: Node<'_>) -> Span {
        let mut c = stmt.walk();
        let at = stmt.children(&mut c).find(|n| n.kind() == "default").unwrap_or(stmt);
        self.span(at)
    }

    fn export_default(&mut self, stmt: Node<'_>) {
        self.exports.push(ExportDecl {
            name: "default".into(),
            type_only: false,
            span: self.default_span(stmt),
            uses: Vec::new(),
        });
    }

    /// The names an exported declaration introduces, at their identifiers.
    fn declared(&self, node: Node<'_>, out: &mut Vec<ExportDecl>) {
        let ty = matches!(node.kind(), "interface_declaration" | "type_alias_declaration");
        match node.kind() {
            "function_declaration"
            | "generator_function_declaration"
            | "function_signature"
            | "class_declaration"
            | "abstract_class_declaration"
            | "class"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "internal_module"
            | "module" => {
                if let Some(name) = node.child_by_field_name("name") {
                    out.push(ExportDecl {
                        name: self.name(name),
                        type_only: ty,
                        span: self.span(name),
                        uses: self.signature_types(node),
                    });
                }
            }
            "lexical_declaration" | "variable_declaration" => {
                let mut c = node.walk();
                for d in node
                    .named_children(&mut c)
                    .filter(|d| d.kind() == "variable_declarator")
                {
                    if let Some(name) = d.child_by_field_name("name") {
                        let at = out.len();
                        self.pattern_exports(name, out);
                        if name.kind() == "identifier"
                            && let Some(e) = out.get_mut(at)
                        {
                            e.uses = self.signature_types(d);
                        }
                    }
                }
            }
            "ambient_declaration" => {
                let mut c = node.walk();
                for inner in node.named_children(&mut c) {
                    self.declared(inner, out);
                }
            }
            _ => {}
        }
    }

    /// The type names a function, class or variable declaration shows its users: everywhere in
    /// the declaration except function bodies (a parameter or return type, a class member's type,
    /// a variable's annotation or initializer). When the export is used, so are those exported
    /// types — knip's rule; a type alias or interface does not pass its own uses on.
    fn signature_types(&self, node: Node<'_>) -> Vec<String> {
        if !matches!(
            node.kind(),
            "function_declaration"
                | "generator_function_declaration"
                | "function_signature"
                | "class_declaration"
                | "abstract_class_declaration"
                | "class"
                | "variable_declarator"
        ) {
            return Vec::new();
        }
        let own = node.child_by_field_name("name").map(|n| n.id());
        let mut parts: Vec<Node<'_>> = vec![node];
        let mut names = Vec::new();
        while let Some(n) = parts.pop() {
            if n.kind() == "statement_block" || Some(n.id()) == own {
                continue;
            }
            if n.kind() == "type_identifier" {
                names.push(self.text(n));
                continue;
            }
            let mut c = n.walk();
            parts.extend(n.named_children(&mut c));
        }
        names.sort();
        names.dedup();
        names
    }

    /// `export const { a, b: c } = …` exports `a` and `c`.
    fn pattern_exports(&self, node: Node<'_>, out: &mut Vec<ExportDecl>) {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => out.push(ExportDecl {
                name: self.text(node),
                type_only: false,
                span: self.span(node),
                uses: Vec::new(),
            }),
            // `a = fallback` / `{ a = fallback }`: only the left side is bound.
            "assignment_pattern" | "object_assignment_pattern" => {
                if let Some(left) = node.child_by_field_name("left") {
                    self.pattern_exports(left, out);
                }
            }
            _ => {
                let key = (node.kind() == "pair_pattern")
                    .then(|| node.child_by_field_name("key"))
                    .flatten();
                let mut c = node.walk();
                for child in node.named_children(&mut c) {
                    if key.is_some_and(|k| k.id() == child.id()) {
                        continue;
                    }
                    self.pattern_exports(child, out);
                }
            }
        }
    }

    /// Record the names a top-level declaration defines.
    fn declaration(&mut self, node: Node<'_>) {
        match node.kind() {
            "function_declaration"
            | "generator_function_declaration"
            | "function_signature"
            | "class_declaration"
            | "abstract_class_declaration"
            | "class"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "internal_module"
            | "module" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let n = self.name(name);
                    self.defined.insert(n);
                }
            }
            "lexical_declaration" | "variable_declaration" => {
                let mut c = node.walk();
                let decls: Vec<Node<'_>> = node
                    .named_children(&mut c)
                    .filter(|d| d.kind() == "variable_declarator")
                    .collect();
                for d in decls {
                    if let Some(name) = d.child_by_field_name("name") {
                        self.pattern_names(name);
                    }
                }
            }
            "ambient_declaration" => {
                let mut c = node.walk();
                let inner: Vec<Node<'_>> = node.named_children(&mut c).collect();
                for i in inner {
                    self.declaration(i);
                }
            }
            _ => {}
        }
    }

    fn pattern_names(&mut self, node: Node<'_>) {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                let n = self.text(node);
                self.defined.insert(n);
            }
            _ => {
                let mut c = node.walk();
                let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
                for child in children {
                    // `{ key: value }` binds `value`, not `key`.
                    if node.kind() == "pair_pattern"
                        && node.child_by_field_name("key").map(|k| k.id()) == Some(child.id())
                    {
                        continue;
                    }
                    self.pattern_names(child);
                }
            }
        }
    }

    /// Walk the whole file: classify identifier uses, and find `import()` / `require()` calls.
    fn scan(&mut self, node: Node<'_>, in_type: bool, in_fn: bool) {
        let kind = node.kind();
        match kind {
            "import_statement" => return,
            "export_statement" if node.child_by_field_name("source").is_some() => return,
            "export_clause" | "import_specifier" => return,
            "identifier" => {
                let name = self.text(node);
                let u = self.usage.entry(name).or_default();
                if in_type {
                    u.ty = true
                } else {
                    u.value = true
                }
                return;
            }
            "type_identifier" => {
                let name = self.text(node);
                self.usage.entry(name).or_default().ty = true;
                return;
            }
            "shorthand_property_identifier" => {
                let name = self.text(node);
                self.usage.entry(name).or_default().value = true;
                return;
            }
            "decorator" => self.decorated = true,
            "new_expression" => {
                let loaded = self.module_url(node);
                self.loads.extend(loaded);
            }
            "call_expression" => {
                if let Some(raw) = self.call(node, in_type, in_fn) {
                    self.raws.push(raw);
                }
                // An immediately-invoked function runs at load time: its body is not deferred.
                if let Some(callee) = node.child_by_field_name("function") {
                    let mut f = callee;
                    while f.kind() == "parenthesized_expression" {
                        let mut c = f.walk();
                        match f.named_children(&mut c).next() {
                            Some(inner) => f = inner,
                            None => break,
                        }
                    }
                    if matches!(f.kind(), "function_expression" | "function" | "arrow_function") {
                        let mut c = node.walk();
                        let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
                        for child in children {
                            if child.id() == callee.id() {
                                let mut fc = f.walk();
                                let parts: Vec<Node<'_>> = f.named_children(&mut fc).collect();
                                for part in parts {
                                    self.scan(part, in_type, in_fn);
                                }
                            } else {
                                self.scan(child, in_type, in_fn);
                            }
                        }
                        return;
                    }
                }
            }
            _ => {}
        }
        let in_type = in_type || TYPE_CONTEXTS.contains(&kind);
        let in_fn = in_fn || FUNCTION_KINDS.contains(&kind);
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.named_children(&mut cursor).collect();
        let last = children.len().saturating_sub(1);
        for (i, child) in children.into_iter().enumerate() {
            let tail_type = TYPE_TAIL.contains(&kind) && i == last && i > 0;
            self.scan(child, in_type || tail_type, in_fn);
        }
    }

    /// Whether `node` is what a `new Worker(…)` runs, and `path` names no directory.
    fn is_worker(&self, node: Node<'_>, path: &str) -> bool {
        let outer = node.parent().and_then(|args| args.parent());
        let class = outer.and_then(|n| n.child_by_field_name("constructor"));
        class.is_some_and(|c| matches!(self.text(c).as_str(), "Worker" | "SharedWorker"))
            && !path.ends_with('/')
            && !path.ends_with("..")
            && path != "."
    }

    /// The path in `new URL('./x', import.meta.url)`: a worker, or another file loaded by URL.
    fn module_url(&self, node: Node<'_>) -> Option<String> {
        let args = node.child_by_field_name("arguments")?;
        let mut c = args.walk();
        let args: Vec<Node<'_>> = args.named_children(&mut c).collect();
        let [path, _] = args[..] else { return None };
        (self.text(node.child_by_field_name("constructor")?) == "URL")
            .then(|| self.string(path))
            .flatten()
            // A file, not a directory (`new URL('..', …)`): that loads no `index`. A bundler finds
            // `new Worker(new URL('./worker', …))` without its extension.
            .filter(|p| p.starts_with('.') && (Path::new(p).extension().is_some() || self.is_worker(node, p)))
    }

    /// `import('x')` (deferred, or type-only inside a type) and `require('x')`.
    fn call(&self, node: Node<'_>, in_type: bool, in_fn: bool) -> Option<Raw> {
        let function = node.child_by_field_name("function")?;
        let args = node.child_by_field_name("arguments")?;
        let mut c = args.walk();
        let first = args.named_children(&mut c).next()?;
        let spec = self.string(first)?;
        let kind = match function.kind() {
            "import" if in_type => EdgeKind::TypeOnly,
            "import" => EdgeKind::Deferred,
            "identifier" if self.text(function) == "require" => {
                if in_fn {
                    EdgeKind::Deferred
                } else {
                    EdgeKind::Runtime
                }
            }
            _ => return None,
        };
        Some(Raw {
            specifier: spec,
            symbol: None,
            local: None,
            kind: Some(kind),
            binding: None,
            span: self.span(first),
            side_effect: false,
        })
    }

    /// Which exports name this file's own bindings, now that every import is known.
    fn settle_local_exports(&mut self, imported: &BTreeSet<String>) {
        if let Some((local, span)) = self.default_local.take() {
            if imported.contains(&local) {
                self.exported.entry(local).or_default().push(("default".into(), false));
            } else {
                self.defined.insert("default".into());
                self.exports.push(ExportDecl {
                    name: "default".into(),
                    type_only: false,
                    span,
                    uses: Vec::new(),
                });
            }
        }
        // `export { a as b }` exports this file's own `a`; of an import, it only passes it on.
        for (local, decl) in std::mem::take(&mut self.clause_exports) {
            if !imported.contains(&local) {
                self.exports.push(decl);
            }
        }
        // `export { impl as run }` of a local definition defines `run` here.
        for (local, aliases) in &self.exported {
            if !imported.contains(local) {
                self.defined.extend(aliases.iter().map(|(a, _)| a.clone()));
            }
        }
    }

    fn finish(mut self, dialect: Dialect) -> FileFacts {
        let imported: BTreeSet<String> = self.raws.iter().filter_map(|r| r.local.clone()).collect();
        self.settle_local_exports(&imported);
        // Untagged imports take their kind from usage unless the compiler preserves them.
        let infer =
            dialect.typescript && !dialect.elision.preserve && !(dialect.elision.decorator_metadata && self.decorated);
        let mut imports = Vec::with_capacity(self.raws.len());
        for raw in self.raws {
            let exports = raw.local.as_ref().and_then(|l| self.exported.get(l));
            let kind = if dialect.declaration {
                EdgeKind::TypeOnly
            } else {
                raw.kind.unwrap_or_else(|| {
                    let usage = raw
                        .local
                        .as_ref()
                        .and_then(|l| self.usage.get(l))
                        .copied()
                        .unwrap_or_default();
                    let value_export = exports.is_some_and(|e| e.iter().any(|(_, ty)| !ty));
                    let type_export = exports.is_some_and(|e| e.iter().any(|(_, ty)| *ty));
                    let type_only_use = !usage.value && !value_export && (usage.ty || type_export);
                    if infer && type_only_use {
                        EdgeKind::TypeOnly
                    } else {
                        EdgeKind::Runtime
                    }
                })
            };
            // One binding per exported alias (`export { A as B, A as C }`).
            let bindings: Vec<Option<Binding>> = match (&raw.binding, exports) {
                (Some(b), _) => vec![Some(b.clone())],
                (None, Some(e)) if !e.is_empty() => {
                    e.iter().map(|(name, _)| Some(Binding::Name(name.clone()))).collect()
                }
                _ => vec![None],
            };
            for binding in bindings {
                imports.push(Import {
                    spec: ImportSpec::Specifier {
                        specifier: raw.specifier.clone(),
                        names: raw.symbol.clone().into_iter().collect(),
                    },
                    kind,
                    span: raw.span,
                    binding,
                    report_unresolved: true,
                    // `export … from`: the only raws that carry a binding of their own.
                    reexport: raw.binding.is_some(),
                    side_effect: raw.side_effect,
                });
            }
        }
        // One export per name: overloads and merged declarations (`const K` + `type K`) are one
        // binding, at its first declaration, a value when any declaration is.
        self.exports
            .sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.span.cmp(&b.span)));
        self.exports.dedup_by(|later, first| {
            let same = later.name == first.name;
            if same {
                first.type_only &= later.type_only;
                first.uses.append(&mut later.uses);
            }
            same
        });
        for e in &mut self.exports {
            e.uses.sort();
            e.uses.dedup();
        }
        self.exports
            .sort_by(|a, b| a.span.cmp(&b.span).then_with(|| a.name.cmp(&b.name)));
        FileFacts {
            imports,
            defined: self.defined,
            exports: self.exports,
            complexity: 0,
            entry: false,
            loads: self.loads,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(String, Option<String>, EdgeKind)> {
        extract(src, Dialect::for_extension("ts"))
            .imports
            .into_iter()
            .map(|i| match i.spec {
                ImportSpec::Specifier { specifier, names } => (specifier, names.into_iter().next(), i.kind),
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn classifies_import_kinds() {
        use EdgeKind::*;
        let src = r#"
import type { A } from './a';
import { type B, C } from './b';
import D from './d';
import * as E from './e';
import { F } from './f';
import './side';
const lazy = () => import('./lazy');
type T = typeof import('./types');
let x: D = new C();
function g(e: E.Thing): F { return null as unknown as F; }
"#;
        let got = kinds(src);
        let expect = [
            ("./a", Some("A"), TypeOnly),
            ("./b", Some("B"), TypeOnly),
            ("./b", Some("C"), Runtime),
            ("./d", Some("default"), TypeOnly),
            ("./e", None, TypeOnly),
            ("./f", Some("F"), TypeOnly),
            ("./side", None, Runtime),
            ("./lazy", None, Deferred),
            ("./types", None, TypeOnly),
        ];
        let got: Vec<(&str, Option<&str>, EdgeKind)> =
            got.iter().map(|(s, n, k)| (s.as_str(), n.as_deref(), *k)).collect();
        assert_eq!(got, expect);
    }

    #[test]
    fn javascript_never_infers_type_only() {
        let facts = extract("import { A } from './a';\n", Dialect::for_extension("js"));
        assert_eq!(facts.imports[0].kind, EdgeKind::Runtime);
    }

    #[test]
    fn reexports_bind_names() {
        let facts = extract(
            "export { a as b } from './a';\nexport * from './c';\nimport { d } from './d';\nexport { d };\nexport const e = 1;\nexport default function f() {}\n",
            Dialect::for_extension("ts"),
        );
        let bindings: Vec<Option<Binding>> = facts.imports.iter().map(|i| i.binding.clone()).collect();
        assert_eq!(
            bindings,
            vec![
                Some(Binding::Name("b".into())),
                Some(Binding::Glob),
                Some(Binding::Name("d".into()))
            ]
        );
        assert_eq!(
            facts.imports[2].kind,
            EdgeKind::Runtime,
            "a re-exported import is a value use"
        );
        assert!(facts.defined.contains("e") && facts.defined.contains("f") && facts.defined.contains("default"));
    }

    fn exports(src: &str) -> Vec<(String, bool)> {
        extract(src, Dialect::for_extension("ts"))
            .exports
            .into_iter()
            .map(|e| (e.name, e.type_only))
            .collect()
    }

    #[test]
    fn exports_are_own_declarations_not_reexports() {
        let got = exports(
            "export { a as b } from './a';\nexport * from './c';\nimport { d } from './d';\nexport { d };\n\
             export const e = 1, { g, h: i } = o;\nexport type T = 1;\nexport interface I {}\n\
             function j() {}\nexport { j as k, j };\nexport default function f() {}\n",
        );
        assert_eq!(
            got,
            [
                ("e", false),
                ("g", false),
                ("i", false),
                ("T", true),
                ("I", true),
                ("k", false),
                ("j", false),
                ("default", false)
            ]
            .map(|(n, t)| (n.to_string(), t))
        );
        // `export default <local>` exports `default`; of an import, it only passes it on.
        assert_eq!(
            exports("const a = 1;\nexport default a;\n"),
            [("default".to_string(), false)]
        );
        assert!(exports("import a from './a';\nexport default a;\n").is_empty());
        let reexports: Vec<bool> = extract(
            "export { a } from './a';\nimport { b } from './b';\nexport { b };\n",
            Dialect::for_extension("ts"),
        )
        .imports
        .iter()
        .map(|i| i.reexport)
        .collect();
        assert_eq!(
            reexports,
            [true, false],
            "an import that is also re-exported is still a use"
        );
    }

    fn dialect(ext: &str, f: impl FnOnce(&mut Dialect)) -> Dialect {
        let mut d = Dialect::for_extension(ext);
        f(&mut d);
        d
    }

    #[test]
    fn declaration_files_only_have_type_edges() {
        let facts = extract(
            "export { C } from './c';\nexport * from './d';\nimport { E } from './e';\nexport declare const x: E;\n",
            dialect("ts", |d| d.declaration = true),
        );
        assert!(facts.imports.iter().all(|i| i.kind == EdgeKind::TypeOnly));
    }

    #[test]
    fn preserved_imports_are_not_inferred_type_only() {
        let src = "import { A } from './a';\nlet x: A;\n";
        let verbatim = dialect("ts", |d| d.elision.preserve = true);
        assert_eq!(extract(src, verbatim).imports[0].kind, EdgeKind::Runtime);
        let decorated = "import { Repo } from './repo';\n@Injectable()\nclass S { constructor(private r: Repo) {} }\n";
        let metadata = dialect("ts", |d| d.elision.decorator_metadata = true);
        assert_eq!(extract(decorated, metadata).imports[0].kind, EdgeKind::Runtime);
        assert_eq!(
            extract(decorated, Dialect::for_extension("ts")).imports[0].kind,
            EdgeKind::TypeOnly
        );
        // Metadata only matters in files that use decorators.
        assert_eq!(extract(src, metadata).imports[0].kind, EdgeKind::TypeOnly);
    }

    #[test]
    fn export_type_star_is_type_only() {
        let got = kinds("export type * from './a';\nexport type * as N from './b';\nexport * from './c';\n");
        let k: Vec<EdgeKind> = got.iter().map(|g| g.2).collect();
        assert_eq!(k, [EdgeKind::TypeOnly, EdgeKind::TypeOnly, EdgeKind::Runtime]);
    }

    #[test]
    fn iife_runs_at_load() {
        use EdgeKind::*;
        let got =
            kinds("(function () { require('./a'); })();\n(() => require('./b'))();\nconst f = () => require('./c');\n");
        let k: Vec<EdgeKind> = got.iter().map(|g| g.2).collect();
        assert_eq!(k, [Runtime, Runtime, Deferred]);
    }

    #[test]
    fn local_aliases_are_defined_and_every_alias_binds() {
        let facts = extract(
            "function impl() {}\nexport { impl as run, impl as default };\nimport { A } from './a';\nexport { A as B, A as C };\n",
            Dialect::for_extension("ts"),
        );
        assert!(facts.defined.contains("run") && facts.defined.contains("default"));
        let bindings: Vec<Option<Binding>> = facts.imports.iter().map(|i| i.binding.clone()).collect();
        assert_eq!(
            bindings,
            [Some(Binding::Name("B".into())), Some(Binding::Name("C".into()))]
        );
    }

    #[test]
    fn require_in_function_is_deferred() {
        use EdgeKind::*;
        let got = kinds("const a = require('./a');\nfunction f() { return require('./b'); }\n");
        assert_eq!(got[0].2, Runtime);
        assert_eq!(got[1].2, Deferred);
    }

    #[test]
    fn else_if_chains_score_flat() {
        let d = Dialect::for_extension("ts");
        let chain = "if (a) {} else if (b) {} else if (c) {} else if (d) {} else {}";
        let switch = "switch (x) { case 1: break; case 2: break; case 3: break; case 4: break; }";
        assert_eq!(extract(chain, d).complexity, 4);
        assert_eq!(extract(switch, d).complexity, 4);
        // Real nesting still weighs more: 1 + 2 + 3.
        assert_eq!(extract("if (a) { if (b) { if (c) {} } }", d).complexity, 6);
    }
}
