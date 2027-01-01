# React Native accessibility

Four rules, the `a11y` family, check the accessibility problems that matter most in React Native
code. Biome's `a11y` rules are on too, but they are written for HTML elements and say nothing
about `<Image>` or `<Pressable>`.

| Rule | Finds |
|---|---|
| `a11y-pressable-role-or-label` | A pressable with neither a role (`role`, `accessibilityRole`) nor a label (`accessibilityLabel`, `aria-label`, `aria-labelledby`, `accessibilityLabelledBy`) |
| `a11y-valid-role` | A string-literal `accessibilityRole` or `role` that React Native does not accept |
| `a11y-image-description` | An image with neither a description (`alt` or a label) nor a decorative mark |
| `a11y-text-input-label` | A text input with no label |

They run without configuration, at `error`, on `.tsx`, `.jsx`, `.js`, `.mjs` and `.cjs` files.
The `tests` globs are left out, as `copied-code` leaves them out: a test's render is not shipped
UI. A written `exclude` replaces that default. Files under `.minerva/` are never judged.

The rules are tangle's own and run in `tangle check` only. `tangle sync` writes no editor config
for them, so an editor does not show their findings.

## Which elements are judged

An element is judged when its name is bound to one of `react-native`'s own exports in the file,
or when the repository names it in `components`. Anything else is left alone, so a repository
with no React Native code gets no finding.

- **Bound to `react-native`:** a named import (`import { Image, Pressable as P }`), a namespace or
  default import (`<RN.Image>`), `<Animated.Image>` with `Animated` imported, a top-level
  destructured `require('react-native')`, and a top-level `const { Pressable } = RN`. A
  react-native-web app that imports from `react-native` through an alias is covered too.
- **Not bound:** an element of the same name from another package (`react-native-svg`'s `Image`,
  react-native-paper's `TextInput`, which its `label` prop labels) or defined locally. Bindings
  are read at the file's top level, so a parameter or inner variable that shadows a
  `react-native` import is still read as React Native's. An import
  through a re-export (`export { Pressable } from 'react-native'` in a `ui` barrel) is not followed:
  name such a component in `components`.

What each export acts as:

| Kind | `react-native` exports |
|---|---|
| pressable | `Pressable`, `TouchableOpacity`, `TouchableHighlight`, `TouchableWithoutFeedback`, `TouchableNativeFeedback` |
| image | `Image`, `Animated.Image` |
| text input | `TextInput` |

Every other export (`View`, `Text`, …) is judged by `a11y-valid-role` only. `Button` is not a
pressable here, because its required `title` is its label, and `ImageBackground` is not an image,
because its image is a background behind its children.

## Components of your own

A repository names its own components and what they act as:

```toml
[rules.a11y-pressable-role-or-label]
# Given on any of the four a11y rules, the table applies to all four.
components = { IconButton = "pressable", Avatar = "image", Field = "text-input", "Icon.Button" = "pressable" }
```

- A name is matched as written in the element (`Icon.Button` for `<Icon.Button>`), the way
  Biome's `noReactNativeRawText` `skip` names text components. Naming a component mostly adds
  findings, but one named as a pressable is also a unit that names what it holds, as any
  pressable is: a `<MyButton accessibilityLabel="Close">` passes the `<Image>` inside it.
- A named component is judged as if it passes its props to a bare React Native element. Name only
  components that set no role or label of their own. Tamagui's `Button`, for example, sets
  `role="button"` itself: named as a pressable, every use of it would be reported.
- Two limits of matching by name: an aliased import (`import { IconButton as IB }`) is not matched,
  and a different component with the same name elsewhere is judged too. Narrow the second with the
  rule's `paths` and `exclude`.
- A name bound to `react-native` in a file keeps React Native's kind there:
  `Button = "pressable"` does not judge React Native's own `Button`.
- A kind other than `pressable`, `image` and `text-input`, or one name given two kinds, is a
  config error.

## What counts

- **Pressable.** A role or a label passes. `TouchableWithoutFeedback` renders no view of its
  own: it renders its only child and passes on only the props it is given, so a role, a label or
  a spread on that child passes it too, as does a child tangle cannot read (`{children}`). That
  child is also the unit that names the images inside it. A pressable left out as one unit passes
  too: itself `accessible={false}` (its children are then read on their own), hidden with `aria-hidden`,
  `accessibilityElementsHidden` or `importantForAccessibility` `"no"` / `"no-hide-descendants"`,
  or inside an element that hides its descendants. A modal's dismiss backdrop is such a case.
  `aria-hidden` hides only as `true` (`aria-hidden` or `aria-hidden={true}`): React Native reads
  the string `"true"` as no mark, and so does the rule. JSX passed in a prop
  (`<View aria-hidden render={<Image … />} />`) is enclosed by the element it is passed to.
- **Image.** A description (`alt`, or any of the labels) passes, and so does a decorative mark:
  `accessible={false}`, `aria-hidden` or `accessibilityElementsHidden` true,
  `importantForAccessibility` `"no"` or `"no-hide-descendants"`, or a role of `none` (or
  `presentation` for `role`). An image is also passed when an enclosing element names it. A
  pressable, or an element with `accessible` true, is read by a screen reader as one unit named by
  its children. So an image beside a `<Text>` in it is named by the text, and one inside a
  pressable with a label by the label. An image is reported as the only content of such an
  element when the element has no label and holds nothing else that could name it: an icon-only
  button. A nested pressable is a control of its own and names nothing around it. A pressable with
  `accessible={false}` neither names nor hides what it holds.
- **Text input.** A label passes, and so does a hiding mark on the input or an enclosing element.
  On an enclosing element, `importantForAccessibility="no"` leaves out only that element, not
  the input inside it, so only `"no-hide-descendants"`, `aria-hidden` and
  `accessibilityElementsHidden` count there.
  `placeholder` is not a label: it disappears once text is typed, and WCAG 2.2's 3.3.2 does not
  accept it as one.
- **Roles.** `accessibilityRole` takes React Native's `AccessibilityRole` values (40 in 0.89.1) and
  `role` its `Role` values (65, the ARIA roles it supports). React Native's type for
  `accessibilityRole` also admits any string, so tsc accepts a misspelled one; this rule does not.

Two of these are policy rather than fact, and say so. React Native's `Image` is not an
accessibility element unless `accessible` is true, so a screen reader skips a bare `<Image>`; the
rule asks for the intent to be written down, a description or a decorative mark. A screen reader
may announce a placeholder; the rule asks for a label.

## What is not judged

Nothing that tangle cannot read as a literal is reported:

- an element with a spread attribute (`{...props}`) is not judged for a missing prop, because the
  spread may carry it;
- a prop whose value is not a literal (`accessibilityLabel={t('save')}`, `accessible={isOn}`)
  counts as present. An empty string (`accessibilityLabel=""`) does not, and a literal `false`
  (`aria-hidden={false}`) is no mark;
- an image or text input inside an element with a spread is not judged for a missing prop, and
  neither is any element inside one with a non-literal `accessible`, `aria-hidden`,
  `accessibilityElementsHidden` or `importantForAccessibility`, or whose opening tag holds a
  parse error;
- an image in a pressable (or an `accessible` element) that also holds a parse error, or that is
  passed to it in a prop, is not reported as its only content: what else names it is unknown;
- an element whose opening tag holds a parse error (a syntax error, or Flow syntax the TypeScript
  grammar does not read) is not judged at all, nor is one inside a stretch of the file the parser
  could not read, whose enclosing elements are unknown. The rest of the file is judged, and the
  run does not fail;
- elements created by `React.createElement` or `Animated.createAnimatedComponent`.

`a11y-valid-role` needs no context: it judges a string-literal role on every judged element but
the two the last parse-error bullet leaves out entirely.

## Findings and exemptions

A finding is fingerprinted by its file, rule and element name, never by line. Same-named
elements in one file share one [baseline](../baselines.md) entry, held to their count. An inline
exemption in a JSX comment works on the line above the element:

```tsx
{/* tangle: allow a11y-image-description permanent: <reason> (<record>) */}
<Image source={logo} />
```

## Rules of eslint-plugin-react-native-a11y not reproduced

- `has-valid-accessibility-traits`, `has-valid-accessibility-component-type` and
  `has-valid-accessibility-states`: they check props React Native has removed.
- `has-valid-accessibility-ignores-invert-colors`: it is about colour inversion, not a description.
- The rules that check prop values (`accessibilityState`, `accessibilityValue`,
  `accessibilityActions`, `importantForAccessibility`, `accessibilityLiveRegion`): tsc checks
  their types in a TypeScript project.
