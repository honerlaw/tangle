//! Each case the rules judge, and each they leave alone: binding, roles and the trial here,
//! marks and enclosing elements in `marks`.

mod marks;

use crate::bindings::Bindings;
use crate::judge::{Check, judge};
use crate::kinds::{Kind, Kinds};
use crate::roles::{ACCESSIBILITY_ROLES, ROLES};
use std::collections::BTreeMap;
use tangle_shape::Lang;

const RN: &str = "import { Pressable, TouchableOpacity, Image, TextInput, View, Text, Animated, Button, TouchableHighlight, TouchableNativeFeedback, TouchableWithoutFeedback } from 'react-native';\n";

/// `(check, element name)` for each violation in `body`, with `components` named.
pub(super) fn with(src: &str, components: &[(&str, Kind)]) -> Vec<(Check, String)> {
    let tree = Lang::Tsx.parse(src).unwrap();
    let components: BTreeMap<String, Kind> = components.iter().map(|(n, k)| ((*n).to_string(), *k)).collect();
    let kinds = Kinds {
        bindings: Bindings::read(tree.root_node(), src.as_bytes()),
        components: &components,
    };
    let mut out: Vec<(Check, String)> = judge(tree.root_node(), src.as_bytes(), &kinds)
        .into_iter()
        .map(|v| (v.check, v.name))
        .collect();
    out.sort();
    out
}

/// Violations of `jsx`, rendered in a component of a file that imports React Native's exports.
pub(super) fn rn(jsx: &str) -> Vec<(Check, String)> {
    with(&format!("{RN}export const C = () => (\n{jsx}\n);\n"), &[])
}

/// The messages of `body`'s violations, rendered as in [`rn`].
fn messages(jsx: &str) -> Vec<String> {
    let src = format!("{RN}export const C = () => (\n{jsx}\n);\n");
    let tree = Lang::Tsx.parse(&src).unwrap();
    let components = BTreeMap::new();
    let kinds = Kinds {
        bindings: Bindings::read(tree.root_node(), src.as_bytes()),
        components: &components,
    };
    judge(tree.root_node(), src.as_bytes(), &kinds)
        .into_iter()
        .map(|v| v.message)
        .collect()
}

pub(super) fn one(check: Check, name: &str) -> Vec<(Check, String)> {
    vec![(check, name.to_string())]
}

#[test]
fn the_issues_trial() {
    let jsx = "<Pressable onPress={() => {}}>\n  <Image source={{ uri }} />\n  <TouchableOpacity onPress={() => {}} />\n  <TouchableOpacity accessibilityRole=\"buton\" onPress={f} />\n  <TouchableOpacity role=\"button\" aria-label=\"Save\" />\n  <MyButton onPress={() => {}} />\n</Pressable>";
    let src = format!("{RN}export const C = () => (\n{jsx}\n);\n");
    let expected = vec![
        (Check::PressableRoleOrLabel, "Pressable".to_string()),
        (Check::PressableRoleOrLabel, "TouchableOpacity".to_string()),
        (Check::ValidRole, "TouchableOpacity".to_string()),
    ];
    // `MyButton` may render text that names the Pressable, so its image is not judged.
    assert_eq!(with(&src, &[]), expected);
    // Named a pressable, it is a control of its own: the image is all that could name the
    // Pressable, which has no label.
    let mut expected = expected;
    expected.push((Check::PressableRoleOrLabel, "MyButton".to_string()));
    expected.push((Check::ImageDescription, "Image".to_string()));
    expected.sort();
    assert_eq!(with(&src, &[("MyButton", Kind::Pressable)]), expected);
}

#[test]
fn roles_are_react_natives() {
    assert_eq!(ACCESSIBILITY_ROLES.len(), 40);
    assert_eq!(ROLES.len(), 65);
    for r in ACCESSIBILITY_ROLES {
        assert_eq!(rn(&format!("<View accessibilityRole=\"{r}\" />")), [], "{r}");
    }
    for r in ROLES {
        assert_eq!(rn(&format!("<View role=\"{r}\" />")), [], "{r}");
    }
    assert_eq!(
        rn("<View accessibilityRole=\"buton\" />"),
        one(Check::ValidRole, "View")
    );
    assert_eq!(rn("<View role=\"buton\" />"), one(Check::ValidRole, "View"));
    // `img` is a `Role`, not an `AccessibilityRole`.
    assert_eq!(rn("<View accessibilityRole=\"img\" />"), one(Check::ValidRole, "View"));
    assert_eq!(rn("<View accessibilityRole={r} />"), []);
}

#[test]
fn what_is_bound_to_react_native() {
    let judged = [
        "import { Image as Img } from 'react-native';\nconst a = <Img source={x} />;\n",
        "import * as RN from 'react-native';\nconst a = <RN.Image source={x} />;\n",
        "import RN from 'react-native';\nconst a = <RN.Image source={x} />;\n",
        "import { Animated } from 'react-native';\nconst a = <Animated.Image source={x} />;\n",
        "const { Image } = require('react-native');\nconst a = <Image source={x} />;\n",
        "const { Image: Img } = require(\"react-native\");\nconst a = <Img source={x} />;\n",
        "const RN = require('react-native');\nconst a = <RN.Image source={x} />;\n",
        "import RN from 'react-native';\nconst { Image } = RN;\nconst a = <Image source={x} />;\n",
    ];
    for src in judged {
        assert_eq!(with(src, &[]).len(), 1, "{src}");
    }
    let not = [
        "import { Image } from 'react-native-svg';\nconst a = <Image href={x} />;\n",
        "import { TextInput } from 'react-native-paper';\nconst a = <TextInput label=\"Email\" />;\n",
        "import { View } from 'react-native';\nconst Image = () => null;\nconst a = <Image />;\n",
        "import type { ImageProps } from 'react-native';\nconst a = <Image />;\n",
        "import { ImageBackground } from 'react-native';\nconst a = <ImageBackground source={x} />;\n",
    ];
    for src in not {
        assert_eq!(with(src, &[]), [], "{src}");
    }
}

#[test]
fn react_natives_binding_wins_over_components() {
    let rn_button = "import { Button } from 'react-native';\nconst a = <Button title=\"Save\" onPress={f} />;\n";
    assert_eq!(with(rn_button, &[("Button", Kind::Pressable)]), []);
    let tamagui = "import { Button } from 'tamagui';\nconst a = <Button onPress={f} />;\n";
    assert_eq!(
        with(tamagui, &[("Button", Kind::Pressable)]),
        one(Check::PressableRoleOrLabel, "Button")
    );
    let dotted = "const a = <Icon.Button onPress={f} />;\n";
    assert_eq!(
        with(dotted, &[("Icon.Button", Kind::Pressable)]),
        one(Check::PressableRoleOrLabel, "Icon.Button")
    );
}

#[test]
fn parse_errors_leave_only_the_broken_element_unjudged() {
    // Flow's exact object type and `?string`: the file is read, and fails nothing.
    let flow = "// @flow\nimport { Image } from 'react-native';\ntype P = {| a: ?string |};\nexport default function X(props: P): React.Node { return <Image source={x} />; }\n";
    assert_eq!(with(flow, &[]), one(Check::ImageDescription, "Image"));
    let broken_tag = format!("{RN}const a = <Image source={{x)}} />;\nconst b = <TextInput />;\n");
    assert_eq!(with(&broken_tag, &[]), one(Check::TextInputLabel, "TextInput"));
    // The error lies in a child callback: the pressable's own tag is read, so it is judged.
    let broken_child = format!("{RN}const a = <Pressable onPress={{f}}>{{items.map((i) => i +)}}</Pressable>;\n");
    assert_eq!(with(&broken_child, &[]), one(Check::PressableRoleOrLabel, "Pressable"));
    // An enclosing element's broken tag may hide a mark; a group's broken child may name it.
    let broken_ancestor = format!("{RN}const a = <View aria-hidden={{x)}}>\n  <Image source={{i}} />\n</View>;\n");
    assert_eq!(with(&broken_ancestor, &[]), []);
    let broken_sibling =
        format!("{RN}const a = <Pressable role=\"button\">\n  <Image source={{x}} />\n  {{a)}}\n</Pressable>;\n");
    assert_eq!(with(&broken_sibling, &[]), []);
    // A broken sibling turns the `View` into an `ERROR` node: what encloses the image is unread.
    let inside_error =
        format!("{RN}const a = <View aria-hidden>\n  <Image source={{i}} />\n  <Text>{{</Text>\n</View>;\n");
    assert_eq!(with(&inside_error, &[]), []);
}

#[test]
fn a_role_message_names_values_of_its_own_prop() {
    let role = messages("<View role=\"image\" />");
    assert!(role[0].contains("`img`") && !role[0].contains("`image`"), "{role:?}");
    let accessibility = messages("<View accessibilityRole=\"img\" />");
    assert!(accessibility[0].contains("`image`"), "{accessibility:?}");
}
