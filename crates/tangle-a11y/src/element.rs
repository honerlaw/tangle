//! A JSX element as the rules see it: its name as written, its attributes read as literals where
//! tangle can, and whether its opening tag parsed cleanly.

use std::collections::BTreeMap;
use tree_sitter::Node;

/// An attribute's value, as far as tangle can read it without running the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `accessible` alone, or `{true}`.
    True,
    /// `{false}`.
    False,
    /// `"x"`, `{"x"}`, or a template literal with no substitution.
    Str(String),
    /// Anything else: an identifier, a call, a conditional. It may be anything.
    Unknown,
}

/// Whether something holds: `Maybe` when it depends on a value tangle cannot read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tri {
    Yes,
    No,
    Maybe,
}

impl Tri {
    /// At least one holds: `Yes` if any is `Yes`, else `Maybe` if any is `Maybe`.
    pub fn any(items: impl IntoIterator<Item = Tri>) -> Tri {
        let mut out = Tri::No;
        for t in items {
            match t {
                Tri::Yes => return Tri::Yes,
                Tri::Maybe => out = Tri::Maybe,
                Tri::No => {}
            }
        }
        out
    }
}

/// An opening or self-closing JSX element.
pub struct Element<'t> {
    /// The opening tag (`jsx_opening_element` or `jsx_self_closing_element`).
    pub tag: Node<'t>,
    /// The name as written: `Image`, `RN.Image`, `Animated.Image`.
    pub name: String,
    pub attrs: BTreeMap<String, Value>,
    /// A `{...props}` attribute, which may carry any prop.
    pub spread: bool,
    /// The opening tag holds a parse error, so its attributes may be misread.
    pub broken: bool,
}

impl<'t> Element<'t> {
    /// The element a `jsx_element` or `jsx_self_closing_element` node opens, or `None` for a
    /// fragment or a namespaced name (`<svg:g>`).
    pub fn read(node: Node<'t>, src: &[u8]) -> Option<Element<'t>> {
        let tag = match node.kind() {
            "jsx_self_closing_element" => node,
            "jsx_element" => node.child_by_field_name("open_tag")?,
            _ => return None,
        };
        let name = element_name(tag.child_by_field_name("name")?, src)?;
        let mut attrs = BTreeMap::new();
        let mut spread = false;
        let mut cursor = tag.walk();
        for attr in tag.children_by_field_name("attribute", &mut cursor) {
            match attr.kind() {
                "jsx_attribute" => {
                    if let Some((key, value)) = attribute(attr, src) {
                        attrs.insert(key, value);
                    }
                }
                _ => spread = true,
            }
        }
        Some(Element {
            tag,
            name,
            attrs,
            spread,
            broken: tag.has_error(),
        })
    }

    /// Whether the attribute is written with a literal equal to `value` (`Yes`), with a value
    /// tangle cannot read (`Maybe`), or not (`No`).
    pub fn is(&self, key: &str, value: &Value) -> Tri {
        match self.attrs.get(key) {
            Some(v) if v == value => Tri::Yes,
            Some(Value::Unknown) => Tri::Maybe,
            _ => Tri::No,
        }
    }

    /// Whether the attribute is a string literal among `values`, or may be one.
    pub fn is_one_of(&self, key: &str, values: &[&str]) -> Tri {
        match self.attrs.get(key) {
            Some(Value::Str(s)) if values.contains(&s.as_str()) => Tri::Yes,
            Some(Value::Unknown) => Tri::Maybe,
            _ => Tri::No,
        }
    }

    /// Whether any of `keys` gives a name or a role: a non-empty string, or a value tangle
    /// cannot read. `{true}`, `{false}` and `""` give none.
    pub fn names(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| match self.attrs.get(*k) {
            Some(Value::Str(s)) => !s.trim().is_empty(),
            Some(Value::Unknown) => true,
            _ => false,
        })
    }
}

/// `Image`, `RN.Image`, `A.B.C`; `None` for a namespaced name.
fn element_name(node: Node<'_>, src: &[u8]) -> Option<String> {
    match node.kind() {
        "identifier" | "jsx_identifier" => node.utf8_text(src).ok().map(str::to_string),
        "member_expression" | "nested_identifier" => {
            let object = element_name(node.child_by_field_name("object")?, src)?;
            let property = node.child_by_field_name("property")?.utf8_text(src).ok()?;
            Some(format!("{object}.{property}"))
        }
        _ => None,
    }
}

fn attribute(attr: Node<'_>, src: &[u8]) -> Option<(String, Value)> {
    let key_node = attr.named_child(0)?;
    if key_node.kind() != "property_identifier" {
        return None;
    }
    let key = key_node.utf8_text(src).ok()?.to_string();
    let value = match attr.named_child(1) {
        None => Value::True,
        Some(v) => value(v, src),
    };
    Some((key, value))
}

fn value(node: Node<'_>, src: &[u8]) -> Value {
    match node.kind() {
        "string" => Value::Str(string_text(node, src)),
        "jsx_expression" => match node.named_child(0) {
            Some(inner) => literal(inner, src),
            None => Value::Unknown,
        },
        _ => Value::Unknown,
    }
}

/// A literal expression inside `{…}`.
fn literal(node: Node<'_>, src: &[u8]) -> Value {
    match node.kind() {
        "true" => Value::True,
        "false" => Value::False,
        "string" => Value::Str(string_text(node, src)),
        "template_string" if node.named_child_count() == 0 || only_fragments(node) => {
            let raw = node.utf8_text(src).unwrap_or("");
            Value::Str(raw.trim_matches('`').to_string())
        }
        "parenthesized_expression" => node.named_child(0).map_or(Value::Unknown, |n| literal(n, src)),
        _ => Value::Unknown,
    }
}

fn only_fragments(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).all(|c| c.kind() == "string_fragment")
}

/// A string literal's text without its quotes. Escapes are kept as written: a role or label
/// never needs one to be judged.
fn string_text(node: Node<'_>, src: &[u8]) -> String {
    let raw = node.utf8_text(src).unwrap_or("");
    raw.get(1..raw.len().saturating_sub(1)).unwrap_or("").to_string()
}
