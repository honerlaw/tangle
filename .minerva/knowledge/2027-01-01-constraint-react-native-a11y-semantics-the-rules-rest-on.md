# The React Native accessibility semantics the `a11y` rules rest on

**Date**: 2027-01-01
**Type**: constraint
**Theme**: react-native-a11y
**Summary**: `aria-hidden` hides only as `true`; `TouchableWithoutFeedback` renders its child; nested pressables name nothing
**Context**: .minerva/work/2026-12-31-react-native-a11y-rules (see git history if the worktree has been cleaned up)

## Context
Each rule's passes and findings follow what React Native does at runtime, read from its source (`node_modules/react-native/Libraries/`, 0.86.3 and 0.89.1 types). Several looked different from the props' names.

## Finding
- `aria-hidden` hides only when `=== true` (`Components/View/View.js`, `Image/Image.android.js`). The string `"true"` is no mark.
- `TouchableWithoutFeedback` renders no view. It clones its only child (`React.Children.only`) and copies a prop onto it only when the prop is defined, setting `accessible: props.accessible !== false`. So the child's own role and label are what is announced, and the child is the unit that names the images inside it.
- `Image` is not an accessibility element unless `accessible` is true, so a screen reader skips a bare `<Image>`. Reporting one is a written policy (state a description or a decorative mark), not a fact about what is announced. The same goes for a text input labelled only by `placeholder`.
- A pressable, or an element with `accessible` true, is focused as one unit named by its children. A nested pressable is a separate focus target and adds nothing to its parent's name.
- `importantForAccessibility="no"` leaves out only its own element. Only `"no-hide-descendants"`, `aria-hidden` and `accessibilityElementsHidden` hide what an element holds.
- React Native's `AccessibilityRole` type ends in `| string`, so tsc accepts a misspelled `accessibilityRole`. `Role` and `AccessibilityRole` take different literals: `img` for `role`, `image` for `accessibilityRole`.

## Implications
A change to these rules should be checked against React Native's source, not against prop names or the ARIA meaning of a prop. The role lists in `crates/tangle-a11y/src/roles.rs` are copied from React Native 0.89.1 and need re-copying when React Native adds a role.

## Related
- [[2027-01-01-decision-react-native-a11y-rules-judge-only-elements-bound-to-react-native]] — the rules these facts serve
