//! One file's findings: every JSX element whose name is bound to `react-native` or named in
//! `components`, judged against its own attributes and the elements that enclose it.

use crate::ancestors::{Around, around};
use crate::element::{Element, Tri, Value};
use crate::kinds::{Kind, Kinds, LABELS};
use crate::roles::{ACCESSIBILITY_ROLES, ROLES};
use tree_sitter::Node;

const ROLE_PROPS: [&str; 2] = ["accessibilityRole", "role"];

/// Which rule a violation is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    PressableRoleOrLabel,
    ValidRole,
    ImageDescription,
    TextInputLabel,
}

/// One element that breaks one rule.
#[derive(Debug)]
pub struct Violation<'t> {
    pub check: Check,
    /// The element's name as written.
    pub name: String,
    pub tag: Node<'t>,
    pub message: String,
}

/// Every violation in the tree under `root`. An element inside an `ERROR` node is not judged:
/// the elements that enclose it were not read, so what hides or names it is unknown.
pub fn judge<'t>(root: Node<'t>, src: &[u8], kinds: &Kinds<'_>) -> Vec<Violation<'t>> {
    let mut out = Vec::new();
    let mut stack = vec![(root, false)];
    while let Some((node, in_error)) = stack.pop() {
        let mut cursor = node.walk();
        let inner = in_error || node.is_error();
        stack.extend(node.children(&mut cursor).map(|child| (child, inner)));
        if in_error {
            continue;
        }
        let Some(el) = Element::read(node, src) else { continue };
        let Some(kind) = kinds.of(&el) else { continue };
        if el.broken {
            continue;
        }
        out.extend(invalid_roles(&el));
        let found = match kind {
            Kind::Pressable => pressable(node, &el, src, kinds),
            Kind::Image => image(node, &el, src, kinds),
            Kind::TextInput => text_input(node, &el, src, kinds),
            Kind::Other => None,
        };
        out.extend(found);
    }
    out
}

fn invalid_roles<'t>(el: &Element<'t>) -> Vec<Violation<'t>> {
    ROLE_PROPS
        .iter()
        .filter_map(|prop| {
            let Some(Value::Str(role)) = el.attrs.get(*prop) else {
                return None;
            };
            let valid: &[&str] = if *prop == "role" { &ROLES } else { &ACCESSIBILITY_ROLES };
            if valid.contains(&role.as_str()) {
                return None;
            }
            Some(violation(
                Check::ValidRole,
                el,
                format!(
                    "`{}` has `{prop}=\"{role}\"`, which is not one of React Native's `{}` values ({}, …)",
                    el.name,
                    if *prop == "role" { "Role" } else { "AccessibilityRole" },
                    if *prop == "role" {
                        "`button`, `link`, `img`"
                    } else {
                        "`button`, `link`, `image`"
                    }
                ),
            ))
        })
        .collect()
}

/// Hidden from assistive technology by its own marks (`Maybe` when one is not a literal).
fn hidden_by_itself(el: &Element<'_>) -> Tri {
    Tri::any([
        el.is("aria-hidden", &Value::True),
        el.is("accessibilityElementsHidden", &Value::True),
        el.is_one_of("importantForAccessibility", &["no", "no-hide-descendants"]),
    ])
}

fn pressable<'t>(node: Node<'t>, el: &Element<'t>, src: &[u8], kinds: &Kinds<'_>) -> Option<Violation<'t>> {
    if el.spread || el.names(&ROLE_PROPS) || el.names(&LABELS) {
        return None;
    }
    let left_out = Tri::any([el.is("accessible", &Value::False), hidden_by_itself(el)]);
    if left_out != Tri::No {
        return None;
    }
    // `TouchableWithoutFeedback` renders its only child, passing on only the props it is given:
    // the child's own role or label is what is read.
    let clones = kinds.bindings.export(&el.name).as_deref() == Some("TouchableWithoutFeedback");
    if clones && child_names_itself(node, src) != Tri::No {
        return None;
    }
    if around(node, src, kinds, Kind::Pressable) != Around::Judged(None) {
        return None;
    }
    Some(violation(
        Check::PressableRoleOrLabel,
        el,
        format!(
            "`{}` has neither a role nor a label: add `accessibilityRole`/`role`, or `accessibilityLabel`/`aria-label`",
            el.name
        ),
    ))
}

/// Whether `node`'s element children carry a role, a label or a spread, or an expression child
/// may render one.
fn child_names_itself(node: Node<'_>, src: &[u8]) -> Tri {
    let mut cursor = node.walk();
    let found: Vec<Tri> = node
        .named_children(&mut cursor)
        .map(|child| match child.kind() {
            "jsx_element" | "jsx_self_closing_element" => match Element::read(child, src) {
                Some(c) if c.spread || c.names(&ROLE_PROPS) || c.names(&LABELS) => Tri::Yes,
                _ => Tri::No,
            },
            "jsx_expression" => Tri::Maybe,
            _ => Tri::No,
        })
        .collect();
    Tri::any(found)
}

fn image<'t>(node: Node<'t>, el: &Element<'t>, src: &[u8], kinds: &Kinds<'_>) -> Option<Violation<'t>> {
    // An image's description: `alt`, or any label.
    if el.spread || el.names(&["alt"]) || el.names(&LABELS) {
        return None;
    }
    let decorative = Tri::any([
        el.is("accessible", &Value::False),
        hidden_by_itself(el),
        el.is_one_of("role", &["none", "presentation"]),
        el.is_one_of("accessibilityRole", &["none"]),
    ]);
    if decorative != Tri::No {
        return None;
    }
    let message = match around(node, src, kinds, Kind::Image) {
        Around::Judged(None) => format!(
            "`{}` has no description: add `alt` or `accessibilityLabel`, or mark it decorative with `accessible={{false}}`",
            el.name
        ),
        Around::Judged(Some(group)) => format!(
            "`{}` is the only content of `{group}`, which has no label: label `{group}` with `accessibilityLabel`/`aria-label`, or describe the image with `alt`",
            el.name
        ),
        Around::Named | Around::Unjudged => return None,
    };
    Some(violation(Check::ImageDescription, el, message))
}

fn text_input<'t>(node: Node<'t>, el: &Element<'t>, src: &[u8], kinds: &Kinds<'_>) -> Option<Violation<'t>> {
    if el.spread || el.names(&LABELS) || hidden_by_itself(el) != Tri::No {
        return None;
    }
    if around(node, src, kinds, Kind::TextInput) != Around::Judged(None) {
        return None;
    }
    Some(violation(
        Check::TextInputLabel,
        el,
        format!(
            "`{}` has no label: add `accessibilityLabel` or `aria-label` (a `placeholder` is not a label)",
            el.name
        ),
    ))
}

fn violation<'t>(check: Check, el: &Element<'t>, message: String) -> Violation<'t> {
    Violation {
        check,
        name: el.name.clone(),
        tag: el.tag,
        message,
    }
}
