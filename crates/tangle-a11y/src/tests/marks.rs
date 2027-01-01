//! Descriptions, decorative and hiding marks, and what enclosing elements do.

use super::{one, rn};
use crate::judge::Check;

#[test]
fn a_bare_image_and_an_icon_only_button() {
    assert_eq!(rn("<Image source={x} />"), one(Check::ImageDescription, "Image"));
    let icon = "<Pressable role=\"button\" onPress={f}><Image source={x} /></Pressable>";
    assert_eq!(rn(icon), one(Check::ImageDescription, "Image"));
    let wrapped = "<Pressable role=\"button\"><View><Image source={x} /></View></Pressable>";
    assert_eq!(rn(wrapped), one(Check::ImageDescription, "Image"));
    // Named by its text, by its label, or by what it holds besides.
    assert_eq!(
        rn("<Pressable role=\"button\"><Image source={x} /><Text>Save</Text></Pressable>"),
        []
    );
    assert_eq!(
        rn("<Pressable accessibilityLabel=\"Close\"><Image source={x} /></Pressable>"),
        []
    );
    assert_eq!(
        rn("<Pressable role=\"button\"><Image source={x} />{label}</Pressable>"),
        []
    );
    assert_eq!(rn("<View accessible><Image source={x} /><Text>Save</Text></View>"), []);
}

#[test]
fn descriptions_and_decorative_marks() {
    for attrs in [
        "alt=\"A cat\"",
        "accessibilityLabel=\"A cat\"",
        "aria-label={t('cat')}",
        "aria-labelledby=\"cap\"",
        "accessibilityLabelledBy=\"cap\"",
        "accessible={false}",
        "aria-hidden",
        "aria-hidden={true}",
        "accessibilityElementsHidden",
        "importantForAccessibility=\"no\"",
        "importantForAccessibility=\"no-hide-descendants\"",
        "role=\"presentation\"",
        "role=\"none\"",
        "accessibilityRole=\"none\"",
        "accessible={decorative}",
    ] {
        assert_eq!(rn(&format!("<Image source={{x}} {attrs} />")), [], "{attrs}");
    }
    for attrs in [
        "alt=\"\"",
        "accessibilityLabel=\"\"",
        "aria-hidden={false}",
        "accessibilityElementsHidden={false}",
    ] {
        assert_eq!(
            rn(&format!("<Image source={{x}} {attrs} />")),
            one(Check::ImageDescription, "Image"),
            "{attrs}"
        );
    }
}

#[test]
fn hiding_and_unreadable_ancestors() {
    for wrapper in [
        "<View aria-hidden>",
        "<View accessibilityElementsHidden>",
        "<View importantForAccessibility=\"no-hide-descendants\">",
        "<View {...props}>",
        "<View accessible={on}>",
        "<View aria-hidden={hidden}>",
    ] {
        let jsx = format!("{wrapper}<Image source={{x}} /><TextInput /></View>");
        assert_eq!(rn(&jsx), [], "{wrapper}");
    }
    let shown = "<View aria-hidden={false}><Image source={x} /></View>";
    assert_eq!(rn(shown), one(Check::ImageDescription, "Image"));
    // `importantForAccessibility="no"` hides the element, not what it holds.
    let own = "<View importantForAccessibility=\"no\"><Image source={x} /></View>";
    assert_eq!(rn(own), one(Check::ImageDescription, "Image"));
}

#[test]
fn a_pressable_left_out_as_a_unit() {
    assert_eq!(rn("<Pressable onPress={close} accessible={false} />"), []);
    assert_eq!(
        rn("<View accessibilityElementsHidden><Pressable onPress={close} /></View>"),
        []
    );
    assert_eq!(rn("<Pressable onPress={close} aria-hidden />"), []);
    assert_eq!(rn("<Pressable onPress={close} accessibilityElementsHidden />"), []);
    assert_eq!(rn("<Pressable onPress={close} importantForAccessibility=\"no\" />"), []);
    assert_eq!(
        rn("<Pressable onPress={close} importantForAccessibility=\"no-hide-descendants\" />"),
        []
    );
    // Its children are read on their own, so its image is judged as if it were absent.
    let backdrop = "<Pressable accessible={false} onPress={close}><Image source={x} /><Text>x</Text></Pressable>";
    assert_eq!(rn(backdrop), one(Check::ImageDescription, "Image"));
    // A spread around it cannot name it.
    assert_eq!(
        rn("<View {...props}><Pressable onPress={f} /></View>"),
        one(Check::PressableRoleOrLabel, "Pressable")
    );
}

#[test]
fn text_inputs() {
    assert_eq!(
        rn("<TextInput placeholder=\"Email\" />"),
        one(Check::TextInputLabel, "TextInput")
    );
    assert_eq!(rn("<TextInput accessibilityLabel=\"Email\" />"), []);
    assert_eq!(rn("<TextInput aria-label={label} />"), []);
    assert_eq!(rn("<TextInput aria-hidden />"), []);
    assert_eq!(rn("<TextInput accessibilityElementsHidden />"), []);
    // A prop's JSX is enclosed by the element it is passed to.
    assert_eq!(rn("<View aria-hidden render={<TextInput />} />"), []);
    assert_eq!(rn("<View aria-hidden render={<Image source={x} />} />"), []);
    // Where a component places an image passed in a prop is unknown: it is not reported as the
    // group's only content.
    assert_eq!(rn("<Pressable role=\"button\" icon={<Image source={x} />} />"), []);
    assert_eq!(rn("<TextInput importantForAccessibility=\"no\" />"), []);
    assert_eq!(
        rn("<TextInput importantForAccessibility=\"no-hide-descendants\" />"),
        []
    );
    assert_eq!(
        rn("<TextInput aria-hidden={false} />"),
        one(Check::TextInputLabel, "TextInput")
    );
    assert_eq!(
        rn("<TextInput role=\"none\" />"),
        one(Check::TextInputLabel, "TextInput")
    );
}

#[test]
fn spreads_and_unreadable_values() {
    assert_eq!(rn("<Pressable {...props} />"), []);
    assert_eq!(rn("<Image {...props} />"), []);
    assert_eq!(rn("<TextInput {...field} />"), []);
    assert_eq!(rn("<Pressable accessibilityLabel={label} />"), []);
    assert_eq!(rn("<Pressable role={role} />"), []);
    assert_eq!(
        rn("<Pressable accessibilityLabel=\"\" />"),
        one(Check::PressableRoleOrLabel, "Pressable")
    );
}

#[test]
fn every_touchable_is_a_pressable() {
    for touchable in [
        "TouchableHighlight",
        "TouchableNativeFeedback",
        "TouchableWithoutFeedback",
    ] {
        let bare = format!("<{touchable} onPress={{f}}><View /></{touchable}>");
        assert_eq!(rn(&bare), one(Check::PressableRoleOrLabel, touchable), "{bare}");
    }
    // `TouchableWithoutFeedback` renders its child, whose own role and label are read.
    let child = "<TouchableWithoutFeedback onPress={f}><View accessibilityRole=\"button\" accessibilityLabel=\"Close\" /></TouchableWithoutFeedback>";
    assert_eq!(rn(child), []);
    assert_eq!(
        rn("<TouchableWithoutFeedback onPress={f}>{children}</TouchableWithoutFeedback>"),
        []
    );
    // Its child is the unit a screen reader focuses: the child's label names the image in it.
    let labelled = "<TouchableWithoutFeedback onPress={f}><View accessibilityRole=\"button\" accessibilityLabel=\"Close\"><Image source={x} /></View></TouchableWithoutFeedback>";
    assert_eq!(rn(labelled), []);
    let icon_only =
        "<TouchableWithoutFeedback onPress={f}><View><Image source={x} /></View></TouchableWithoutFeedback>";
    let both = [
        (Check::PressableRoleOrLabel, "TouchableWithoutFeedback"),
        (Check::ImageDescription, "Image"),
    ];
    let mut expected: Vec<(Check, String)> = both.iter().map(|(c, n)| (*c, (*n).to_string())).collect();
    expected.sort();
    assert_eq!(rn(icon_only), expected);
    // The others render a view of their own: a labelled child does not label them.
    let highlight = "<TouchableHighlight onPress={f}><View accessibilityLabel=\"Close\" /></TouchableHighlight>";
    assert_eq!(rn(highlight), one(Check::PressableRoleOrLabel, "TouchableHighlight"));
}

#[test]
fn literals_in_braces_and_templates_are_read() {
    for role in ["{\"buton\"}", "{`buton`}", "{(\"buton\")}"] {
        let view = format!("<View role={role} />");
        assert_eq!(rn(&view), one(Check::ValidRole, "View"), "{view}");
    }
    assert_eq!(rn("<View role={`${r}`} />"), []);
    assert_eq!(
        rn("<Image source={x} alt={``} />"),
        one(Check::ImageDescription, "Image")
    );
    assert_eq!(rn("<Image source={x} accessible={(false)} />"), []);
}
