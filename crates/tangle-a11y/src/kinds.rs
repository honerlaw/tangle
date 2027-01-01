//! What an element acts as: React Native's kind when its name is bound to `react-native` in the
//! file, else the kind the repository names in `components`.

use crate::bindings::Bindings;
use crate::element::Element;
use std::collections::BTreeMap;

/// Props that give an element a name.
pub const LABELS: [&str; 4] = [
    "accessibilityLabel",
    "aria-label",
    "aria-labelledby",
    "accessibilityLabelledBy",
];

/// What a judged element acts as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pressable,
    Image,
    TextInput,
    /// Any other export of `react-native` (`View`, `Text`, …): only its role is judged.
    Other,
}

/// The kinds a repository may name in `components`.
pub const NAMED_KINDS: [(&str, Kind); 3] = [
    ("pressable", Kind::Pressable),
    ("image", Kind::Image),
    ("text-input", Kind::TextInput),
];

impl Kind {
    /// The kind of a `react-native` export. `Button` is labelled by its required `title`, and
    /// `ImageBackground`'s image is a background behind its children, so both are `Other`.
    pub fn of_export(export: &str) -> Kind {
        match export {
            "Pressable"
            | "TouchableOpacity"
            | "TouchableHighlight"
            | "TouchableWithoutFeedback"
            | "TouchableNativeFeedback" => Kind::Pressable,
            "Image" | "Animated.Image" => Kind::Image,
            "TextInput" => Kind::TextInput,
            _ => Kind::Other,
        }
    }

    /// The kind a `components` value names.
    pub fn named(value: &str) -> Option<Kind> {
        NAMED_KINDS.iter().find(|(n, _)| *n == value).map(|(_, k)| *k)
    }
}

/// The kind of an element in one file.
pub struct Kinds<'a> {
    pub bindings: Bindings,
    pub components: &'a BTreeMap<String, Kind>,
}

impl Kinds<'_> {
    pub fn of(&self, el: &Element<'_>) -> Option<Kind> {
        match self.bindings.export(&el.name) {
            Some(export) => Some(Kind::of_export(&export)),
            None => self.components.get(&el.name).copied(),
        }
    }
}
