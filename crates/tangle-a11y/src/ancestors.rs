//! What the elements enclosing a judged one do to it: hide it, name it, or leave it judged.

use crate::element::{Element, Tri, Value};
use crate::kinds::{Kind, Kinds, LABELS};
use tree_sitter::Node;

/// The verdict of the enclosing elements.
#[derive(Debug, PartialEq, Eq)]
pub enum Around {
    /// Hidden, or enclosed by something tangle cannot read: not judged.
    Unjudged,
    /// An enclosing accessible element supplies the name.
    Named,
    /// Judged on its own attributes. For an image, `Some(group)` when the innermost enclosing
    /// accessible element has no label and the image is all it holds: an icon-only control.
    Judged(Option<String>),
}

/// The enclosing elements' verdict on `node`, a `kind` element. Any enclosing element that hides
/// its descendants, or whose hiding marks are not literals, leaves it unjudged. For an image or
/// a text input, so does an enclosing spread, which may carry such a mark.
pub fn around(node: Node<'_>, src: &[u8], kinds: &Kinds<'_>, kind: Kind) -> Around {
    let enclosing: Vec<(Node<'_>, Element<'_>)> = enclosing(node, src).collect();
    for (_, anc) in &enclosing {
        if (anc.spread && kind != Kind::Pressable) || hides_descendants(anc) != Tri::No || anc.broken {
            return Around::Unjudged;
        }
    }
    if kind != Kind::Image {
        return Around::Judged(None);
    }
    for (i, (anc_node, anc)) in enclosing.iter().enumerate() {
        match is_group(anc, kinds) {
            Tri::No => continue,
            Tri::Maybe => return Around::Unjudged,
            Tri::Yes => {}
        }
        if anc.names(&LABELS) {
            return Around::Named;
        }
        // `TouchableWithoutFeedback` renders its child as the unit, keeping the child's label.
        let clones = kinds.bindings.export(&anc.name).as_deref() == Some("TouchableWithoutFeedback");
        let (group_node, group) = match i.checked_sub(1) {
            Some(inner) if clones => (enclosing[inner].0, &enclosing[inner].1),
            _ => (*anc_node, anc),
        };
        return named_by(group_node, group, node, src, kinds);
    }
    Around::Judged(None)
}

/// The verdict of `group`, the unit a screen reader focuses, on the `image` inside it.
fn named_by(group_node: Node<'_>, group: &Element<'_>, image: Node<'_>, src: &[u8], kinds: &Kinds<'_>) -> Around {
    if group.names(&LABELS) {
        return Around::Named;
    }
    match other_content(group_node, image, src, kinds) {
        Tri::No => Around::Judged(Some(group.name.clone())),
        Tri::Yes => Around::Named,
        Tri::Maybe => Around::Unjudged,
    }
}

/// The elements enclosing `node`, innermost first: those it is a child of, and those it is passed
/// to in a prop (`<View aria-hidden render={<Image … />} />`).
fn enclosing<'t>(node: Node<'t>, src: &'t [u8]) -> impl Iterator<Item = (Node<'t>, Element<'t>)> + 't {
    std::iter::successors(node.parent(), Node::parent)
        .filter(|n| matches!(n.kind(), "jsx_element" | "jsx_self_closing_element"))
        .filter_map(move |n| Element::read(n, src).map(|e| (n, e)))
}

fn hides_descendants(el: &Element<'_>) -> Tri {
    let unread = [
        "accessible",
        "aria-hidden",
        "accessibilityElementsHidden",
        "importantForAccessibility",
    ]
    .iter()
    .any(|k| el.attrs.get(*k) == Some(&Value::Unknown));
    if unread {
        return Tri::Maybe;
    }
    Tri::any([
        el.is("aria-hidden", &Value::True),
        el.is("accessibilityElementsHidden", &Value::True),
        el.is_one_of("importantForAccessibility", &["no-hide-descendants"]),
    ])
}

/// Whether a screen reader focuses the element as one unit, reading its children as its name:
/// a pressable, unless `accessible={false}`, or any element with `accessible` true.
fn is_group(el: &Element<'_>, kinds: &Kinds<'_>) -> Tri {
    match el.attrs.get("accessible") {
        Some(Value::True) => Tri::Yes,
        Some(Value::False) => Tri::No,
        Some(_) => Tri::Maybe,
        None if kinds.of(el) == Some(Kind::Pressable) => Tri::Yes,
        None => Tri::No,
    }
}

/// Whether `group` holds anything besides `image` that could name it: text, an expression, or an
/// element that is not itself focused as a unit (a nested pressable is a control of its own and
/// names nothing around it). The elements on the way down to the image are wrappers and do not
/// count.
fn other_content(group: Node<'_>, image: Node<'_>, src: &[u8], kinds: &Kinds<'_>) -> Tri {
    // An image passed in one of the group's props is placed where the component chooses.
    let in_a_prop = group
        .child_by_field_name("open_tag")
        .is_none_or(|tag| tag.start_byte() <= image.start_byte() && image.end_byte() <= tag.end_byte());
    if group.has_error() || in_a_prop {
        return Tri::Maybe;
    }
    let mut cursor = group.walk();
    let children: Vec<Node<'_>> = group
        .children(&mut cursor)
        .filter(|c| !matches!(c.kind(), "jsx_opening_element" | "jsx_closing_element"))
        .collect();
    let mut found = Tri::No;
    for child in children {
        let holds_image = child.start_byte() <= image.start_byte() && image.end_byte() <= child.end_byte();
        let here = match (holds_image, child.kind()) {
            (true, _) if child.id() == image.id() => Tri::No,
            (true, "jsx_element") => other_content(child, image, src, kinds),
            (true, _) => Tri::Maybe,
            (false, "jsx_text") if child.utf8_text(src).unwrap_or("").trim().is_empty() => Tri::No,
            (false, "jsx_expression") if only_comments(child) => Tri::No,
            (false, "jsx_element" | "jsx_self_closing_element") => names_a_group(child, src, kinds),
            (false, _) => Tri::Yes,
        };
        found = Tri::any([found, here]);
    }
    found
}

/// Whether an element inside a group adds to its name: it does unless it is a group itself.
fn names_a_group(child: Node<'_>, src: &[u8], kinds: &Kinds<'_>) -> Tri {
    match Element::read(child, src).map(|e| is_group(&e, kinds)) {
        Some(Tri::Yes) => Tri::No,
        Some(Tri::Maybe) => Tri::Maybe,
        _ => Tri::Yes,
    }
}

fn only_comments(expr: Node<'_>) -> bool {
    let mut cursor = expr.walk();
    expr.named_children(&mut cursor).all(|c| c.kind() == "comment")
}
