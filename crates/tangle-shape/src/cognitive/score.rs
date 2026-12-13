//! Cognitive complexity per function, as `eslint-plugin-sonarjs` 4.2.2's `cognitive-complexity`
//! reports it, in every language tangle reads.
//!
//! - Every function, method, closure, lambda and arrow function is its own unit. Nesting starts
//!   at 0 in each one, and a nested function's increments are not added to the function around
//!   it. Code outside every function belongs to no unit.
//! - Structural increments add 1 + the nesting: `if`, loops, `switch`/`match` (once), `catch`
//!   /`except`, conditional expressions. Flat increments add 1: `else if`, `else`, a labelled
//!   `break`/`continue`, and each `&&`/`and` that starts a new run of operators in a logical
//!   chain (parentheses seen through). `||`, `or` and `??` never add; recursion adds nothing.
//! - Nesting rises inside an `if`'s branches, loop bodies, each `switch` case or `match` arm, a
//!   `catch` body and a conditional's two results — never inside a test or a loop header.
//! - A JSX short-circuit (`{cond && <X/>}`: one operator, no conditional in the chain) is free.

use crate::lang::Lang;
use std::collections::HashSet;
use tangle_core::Span;
use tree_sitter::Node;

/// One function's score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitScore {
    /// `f`, `Class.method`, `outer/inner`, `outer/<anonymous #2>`.
    pub name: String,
    pub score: u32,
    /// Where sonarjs reports it: the name, a method's key, `function`, or an arrow's `=>`.
    /// Columns are UTF-16 code units, as ESLint and SARIF count them.
    pub span: Span,
}

/// Which of a node's named children sit one level deeper than it.
#[derive(Clone, Copy)]
enum Deeper {
    None,
    All,
    /// The children in these fields.
    Fields(&'static [&'static str]),
    /// Python `except`: its block.
    Blocks,
    /// Python `a if c else b`: the first and third expressions.
    Results,
}

/// Every function's score in `source`, in source order. `None` when it does not parse.
pub fn score(lang: Lang, source: &str) -> Option<Vec<UnitScore>> {
    let tree = lang.parse(source)?;
    let mut w = Walker {
        lang,
        src: source.as_bytes(),
        considered: HashSet::new(),
        chained_ifs: HashSet::new(),
    };
    Some(w.run(tree.root_node()))
}

struct Frame {
    name: String,
    score: u32,
    span: Span,
    anonymous: u32,
}

enum Item<'t> {
    Enter(Node<'t>, u32),
    Exit,
}

struct Walker<'s> {
    lang: Lang,
    src: &'s [u8],
    /// Logical expressions already scored as part of the chain above them.
    considered: HashSet<usize>,
    /// `if`s that are an `else if`: seen from their else clause, since `parent()` costs depth.
    chained_ifs: HashSet<usize>,
}

impl Walker<'_> {
    fn run(&mut self, root: Node<'_>) -> Vec<UnitScore> {
        let mut out = Vec::new();
        let mut units: Vec<Frame> = Vec::new();
        let mut module_anonymous = 0u32;
        let mut stack = vec![Item::Enter(root, 0)];
        let mut buf = Vec::new();
        while let Some(item) = stack.pop() {
            let (node, nesting) = match item {
                Item::Exit => {
                    let f = units.pop().expect("an exit follows its unit");
                    out.push(UnitScore {
                        name: f.name,
                        score: f.score,
                        span: f.span,
                    });
                    continue;
                }
                Item::Enter(node, nesting) => (node, nesting),
            };
            if self.is_unit(node) {
                let counter = match units.last_mut() {
                    Some(f) => &mut f.anonymous,
                    None => &mut module_anonymous,
                };
                let local = self.local_name(node).unwrap_or_else(|| {
                    *counter += 1;
                    format!("<anonymous #{counter}>")
                });
                let name = match units.last() {
                    Some(f) => format!("{}/{local}", f.name),
                    None if local.starts_with("<anonymous") => format!("<module>/{local}"),
                    None => local,
                };
                let span = Span::from_node_in(&self.report_at(node), self.src);
                units.push(Frame {
                    name,
                    score: 0,
                    span,
                    anonymous: 0,
                });
                stack.push(Item::Exit);
                self.children(node, Deeper::None, &mut buf);
                stack.extend(buf.drain(..).rev().map(|(c, _)| Item::Enter(c, 0)));
                continue;
            }
            let (add, deeper) = self.step(node, nesting);
            if let Some(f) = units.last_mut() {
                f.score = f.score.saturating_add(add);
            }
            self.children(node, deeper, &mut buf);
            stack.extend(
                buf.drain(..)
                    .rev()
                    .map(|(c, d)| Item::Enter(c, nesting.saturating_add(u32::from(d)))),
            );
        }
        out.sort_by_key(|u| (u.span.start_line, u.span.start_column));
        out
    }

    fn is_unit(&self, node: Node<'_>) -> bool {
        let k = node.kind();
        match self.lang {
            Lang::TypeScript | Lang::Tsx => matches!(
                k,
                "function_declaration"
                    | "generator_function_declaration"
                    | "function_expression"
                    | "function"
                    | "generator_function"
                    | "arrow_function"
                    | "method_definition"
            ),
            Lang::Python => matches!(k, "function_definition" | "lambda"),
            Lang::Rust => {
                (k == "function_item" && node.child_by_field_name("body").is_some()) || k == "closure_expression"
            }
        }
    }

    fn text(&self, node: Node<'_>) -> String {
        node.utf8_text(self.src).unwrap_or("").to_string()
    }

    fn field_text(&self, node: Node<'_>, field: &str) -> Option<String> {
        node.child_by_field_name(field).map(|n| self.text(n))
    }

    /// The unit's own name, without its enclosing unit; `None` for an anonymous function.
    fn local_name(&self, node: Node<'_>) -> Option<String> {
        match self.lang {
            Lang::TypeScript | Lang::Tsx => self.ts_name(node),
            Lang::Python => self.py_name(node),
            Lang::Rust => self.rs_name(node),
        }
    }

    fn ts_name(&self, node: Node<'_>) -> Option<String> {
        match node.kind() {
            "function_declaration" | "generator_function_declaration" => {
                Some(self.field_text(node, "name").unwrap_or_else(|| "<default>".into()))
            }
            "method_definition" => {
                let key = self.field_text(node, "name")?;
                // `get x` and `set x` are two functions with one key.
                let mut c = node.walk();
                let accessor = node.children(&mut c).find(|t| matches!(t.kind(), "get" | "set"));
                let key = accessor.map_or(key.clone(), |a| format!("{} {key}", a.kind()));
                Some(format!("{}.{key}", self.ts_holder(node)))
            }
            _ => {
                if let Some(n) = self.field_text(node, "name") {
                    return Some(n);
                }
                let parent = skip_parens_up(node)?;
                match parent.kind() {
                    "variable_declarator" => self.ident(parent, "name"),
                    "pair" => Some(format!(
                        "{}.{}",
                        self.ts_holder(parent),
                        self.field_text(parent, "key")?
                    )),
                    "public_field_definition" => Some(format!(
                        "{}.{}",
                        self.ts_holder(parent),
                        self.field_text(parent, "name")?
                    )),
                    "assignment_expression" => self.ident(parent, "left"),
                    _ => None,
                }
            }
        }
    }

    /// The class or object a member belongs to.
    fn ts_holder(&self, member: Node<'_>) -> String {
        let Some(owner) = member.parent() else {
            return "<object>".into();
        };
        match owner.kind() {
            "class_body" => owner
                .parent()
                .and_then(|c| {
                    // `const K = class { … }` is named by its declarator.
                    self.field_text(c, "name").or_else(|| {
                        skip_parens_up(c)
                            .filter(|p| p.kind() == "variable_declarator")
                            .and_then(|p| self.ident(p, "name"))
                    })
                })
                .unwrap_or_else(|| "<class>".into()),
            "object" => match skip_parens_up(owner) {
                Some(p) if p.kind() == "variable_declarator" => {
                    self.ident(p, "name").unwrap_or_else(|| "<object>".into())
                }
                Some(p) if p.kind() == "pair" => self.field_text(p, "key").unwrap_or_else(|| "<object>".into()),
                Some(p) if p.kind() == "assignment_expression" => {
                    self.ident(p, "left").unwrap_or_else(|| "<object>".into())
                }
                _ => "<object>".into(),
            },
            _ => "<object>".into(),
        }
    }

    fn py_name(&self, node: Node<'_>) -> Option<String> {
        if node.kind() == "lambda" {
            let parent = skip_parens_up(node)?;
            return (parent.kind() == "assignment")
                .then(|| self.ident(parent, "left"))
                .flatten();
        }
        let mut name = self.field_text(node, "name")?;
        // A method: the function's block sits in a class body, perhaps in another class's.
        let mut up = node.parent();
        while let Some(p) = up {
            match p.kind() {
                "decorated_definition" | "block" => up = p.parent(),
                "class_definition" => {
                    name = format!("{}.{name}", self.field_text(p, "name").unwrap_or_default());
                    up = p.parent();
                }
                _ => break,
            }
        }
        Some(name)
    }

    fn rs_name(&self, node: Node<'_>) -> Option<String> {
        if node.kind() == "closure_expression" {
            let parent = skip_parens_up(node)?;
            return (parent.kind() == "let_declaration")
                .then(|| self.ident(parent, "pattern"))
                .flatten();
        }
        let name = self.field_text(node, "name")?;
        let owner = node
            .parent()
            .filter(|p| p.kind() == "declaration_list")
            .and_then(|d| d.parent());
        Some(match owner {
            // `impl Display for X` and `impl Debug for X` both define `fmt`.
            Some(o) if o.kind() == "impl_item" => match o.child_by_field_name("trait") {
                Some(t) => format!("<{} as {}>::{name}", self.rs_type_name(o), bare_type(&self.text(t))),
                None => format!("{}::{name}", self.rs_type_name(o)),
            },
            Some(o) if o.kind() == "trait_item" => {
                format!("{}::{name}", self.field_text(o, "name").unwrap_or_default())
            }
            _ => name,
        })
    }

    /// An impl's type without its arguments or path: `impl<'a> m::Walker<'a>` is `Walker`, so
    /// renaming a lifetime or a module does not re-key the impl's functions.
    fn rs_type_name(&self, impl_item: Node<'_>) -> String {
        bare_type(&self.field_text(impl_item, "type").unwrap_or_default())
    }

    /// A field's text when it is a plain name (an identifier, or a member/attribute access),
    /// not a destructuring pattern.
    fn ident(&self, node: Node<'_>, field: &str) -> Option<String> {
        let n = node.child_by_field_name(field)?;
        matches!(n.kind(), "identifier" | "member_expression" | "attribute").then(|| self.text(n))
    }

    /// The token sonarjs reports a function at (`getMainFunctionTokenLocation`).
    fn report_at<'t>(&self, node: Node<'t>) -> Node<'t> {
        let token = |kind: &str| {
            let mut c = node.walk();
            node.children(&mut c).find(|ch| ch.kind() == kind)
        };
        match (self.lang, node.kind()) {
            (Lang::TypeScript | Lang::Tsx, "arrow_function") => token("=>").unwrap_or(node),
            (Lang::TypeScript | Lang::Tsx, "function_expression" | "function" | "generator_function") => {
                match skip_parens_up(node) {
                    Some(p) if p.kind() == "pair" => p.child_by_field_name("key").unwrap_or(node),
                    _ => token("function").unwrap_or(node),
                }
            }
            (Lang::TypeScript | Lang::Tsx, "function_declaration" | "generator_function_declaration") => node
                .child_by_field_name("name")
                .or_else(|| token("function"))
                .unwrap_or(node),
            _ => node.child_by_field_name("name").unwrap_or(node),
        }
    }

    /// What `node` adds, and which of its named children sit one level deeper.
    fn step(&mut self, node: Node<'_>, nesting: u32) -> (u32, Deeper) {
        let structural = nesting.saturating_add(1);
        let lang = self.lang;
        let ts = matches!(lang, Lang::TypeScript | Lang::Tsx);
        let py = lang == Lang::Python;
        let rs = lang == Lang::Rust;
        match node.kind() {
            "if_statement" | "if_expression" => {
                // `else if` is flat: the `if` is the else clause's only statement.
                let chained = self.chained_ifs.contains(&node.id());
                (if chained { 1 } else { structural }, Deeper::Fields(&["consequence"]))
            }
            "elif_clause" => (1, Deeper::Fields(&["consequence"])),
            "else_clause" => match first_named(node).filter(|c| matches!(c.kind(), "if_statement" | "if_expression")) {
                Some(chained) => {
                    self.chained_ifs.insert(chained.id());
                    (0, Deeper::None)
                }
                None => (1, Deeper::All),
            },
            "for_statement" | "for_in_statement" | "while_statement" | "do_statement" if ts || py => {
                (structural, Deeper::Fields(&["body"]))
            }
            "loop_expression" | "while_expression" | "for_expression" if rs => (structural, Deeper::Fields(&["body"])),
            "switch_statement" => (structural, Deeper::None),
            "switch_body" => (0, Deeper::All),
            "match_statement" | "match_expression" => (structural, Deeper::Fields(&["body"])),
            "catch_clause" => (structural, Deeper::Fields(&["body"])),
            "except_clause" | "except_group_clause" => (structural, Deeper::Blocks),
            "ternary_expression" => (structural, Deeper::Fields(&["consequence", "alternative"])),
            // `a if c else b`: the results are the first and third expressions.
            "conditional_expression" => (structural, Deeper::Results),
            "break_statement" | "continue_statement" => {
                (u32::from(node.child_by_field_name("label").is_some()), Deeper::None)
            }
            "break_expression" | "continue_expression" => {
                let mut c = node.walk();
                let labelled = node.named_children(&mut c).any(|c| c.kind() == "label");
                (u32::from(labelled), Deeper::None)
            }
            "let_declaration" if node.child_by_field_name("alternative").is_some() => {
                (1, Deeper::Fields(&["alternative"]))
            }
            "let_chain" | "binary_expression" | "boolean_operator" if self.logical_op(node).is_some() => {
                (self.chain(node), Deeper::None)
            }
            _ => (0, Deeper::None),
        }
    }

    /// `node`'s named children that can add anything, each marked deeper or not, in `buf`.
    fn children<'t>(&self, node: Node<'t>, deeper: Deeper, buf: &mut Vec<(Node<'t>, bool)>) {
        buf.clear();
        let mut c = node.walk();
        if !c.goto_first_child() {
            return;
        }
        let mut results = 0;
        loop {
            let child = c.node();
            if child.is_named() && !is_comment(child) {
                let d = match deeper {
                    Deeper::None => false,
                    Deeper::All => true,
                    Deeper::Fields(fields) => c.field_name().is_some_and(|f| fields.contains(&f)),
                    Deeper::Blocks => child.kind() == "block",
                    Deeper::Results => {
                        results += 1;
                        results != 2
                    }
                };
                // A leaf is neither a unit nor an increment.
                if child.child_count() > 0 {
                    buf.push((child, d));
                }
            }
            if !c.goto_next_sibling() {
                break;
            }
        }
    }

    /// The operator of a logical expression; a Rust let-chain is a chain of `&&`.
    fn logical_op(&self, node: Node<'_>) -> Option<&'static str> {
        match node.kind() {
            "let_chain" => Some("&&"),
            "binary_expression" | "boolean_operator" => {
                let op = node.child_by_field_name("operator")?;
                ["&&", "||", "??", "and", "or"].into_iter().find(|o| op.kind() == *o)
            }
            _ => None,
        }
    }

    /// What a logical chain adds, scored once from its outermost expression.
    fn chain(&mut self, node: Node<'_>) -> u32 {
        if self.considered.contains(&node.id()) {
            return 0;
        }
        if matches!(self.lang, Lang::TypeScript | Lang::Tsx)
            && skip_parens_up(node).is_some_and(|p| p.kind() == "jsx_expression")
        {
            let root_op = self.logical_op(node).unwrap_or_default();
            let mut members = Vec::new();
            if self.jsx_short_circuit(node, root_op, &mut members) {
                self.considered.extend(members);
                return 0;
            }
        }
        let mut ops = Vec::new();
        self.flatten(node, &mut ops);
        let mut add = 0;
        let mut previous = None;
        for op in ops {
            if matches!(op, "&&" | "and") && previous != Some(op) {
                add += 1;
            }
            previous = Some(op);
        }
        add
    }

    /// The chain's operators in source order, marking every logical expression in it.
    /// Iterative: a minified file's chain can be thousands of operators long.
    fn flatten(&mut self, root: Node<'_>, ops: &mut Vec<&'static str>) {
        enum Step<'t> {
            Visit(Node<'t>),
            Op(&'static str),
        }
        let mut todo = vec![Step::Visit(root)];
        while let Some(step) = todo.pop() {
            let node = match step {
                Step::Op(op) => {
                    ops.push(op);
                    continue;
                }
                Step::Visit(node) => skip_parens_down(node),
            };
            let Some(op) = self.logical_op(node) else {
                continue;
            };
            self.considered.insert(node.id());
            // Pushed in reverse: operands and operators come off in source order.
            for (i, operand) in operands(node).into_iter().enumerate().rev() {
                todo.push(Step::Visit(operand));
                if i > 0 {
                    todo.push(Step::Op(op));
                }
            }
        }
    }

    /// sonarjs's `flattenJsxShortCircuitNodes`: one operator throughout and no conditional.
    fn jsx_short_circuit(&self, root: Node<'_>, root_op: &str, members: &mut Vec<usize>) -> bool {
        let mut todo = vec![root];
        while let Some(node) = todo.pop() {
            let node = skip_parens_down(node);
            if node.kind() == "ternary_expression" {
                return false;
            }
            match self.logical_op(node) {
                Some(op) if op != root_op => return false,
                Some(_) => {
                    members.push(node.id());
                    todo.extend(["right", "left"].iter().filter_map(|f| node.child_by_field_name(f)));
                }
                None => {}
            }
        }
        true
    }
}

/// A type without its arguments or path: `m::Walker<'a>` is `Walker`.
fn bare_type(full: &str) -> String {
    let bare = full.split('<').next().unwrap_or(full);
    bare.rsplit("::").next().unwrap_or(bare).trim().to_string()
}

/// A logical expression's operands in source order: a let-chain's conditions, or left and right.
fn operands(node: Node<'_>) -> Vec<Node<'_>> {
    if node.kind() == "let_chain" {
        return named_children(node).into_iter().filter(|c| !is_comment(*c)).collect();
    }
    ["left", "right"]
        .iter()
        .filter_map(|f| node.child_by_field_name(f))
        .collect()
}

fn first_named(node: Node<'_>) -> Option<Node<'_>> {
    let mut c = node.walk();
    node.named_children(&mut c).find(|c| !is_comment(*c))
}

fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut c = node.walk();
    node.named_children(&mut c).collect()
}

/// A comment, or Python's line continuation: the grammars' extras, which score nothing.
fn is_comment(node: Node<'_>) -> bool {
    node.is_extra()
}

/// The nearest ancestor that is not a parenthesized expression.
fn skip_parens_up(node: Node<'_>) -> Option<Node<'_>> {
    let mut p = node.parent()?;
    while p.kind() == "parenthesized_expression" {
        p = p.parent()?;
    }
    Some(p)
}

/// The expression inside any parentheses.
fn skip_parens_down(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = named_children(node).into_iter().find(|c| !is_comment(*c)) else {
            break;
        };
        node = inner;
    }
    node
}
