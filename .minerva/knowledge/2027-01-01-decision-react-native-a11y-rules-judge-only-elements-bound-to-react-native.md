# React Native accessibility rules judge only elements bound to `react-native` or named in `components`

**Date**: 2027-01-01
**Type**: decision
**Theme**: react-native-a11y
**Summary**: The `a11y` rules judge elements bound to `react-native` or named in `components`, nothing else
**Context**: .minerva/work/2026-12-31-react-native-a11y-rules (see git history if the worktree has been cleaned up)

## Context
Issue #30: tangle 6.0 had no accessibility check for React Native code. Biome's `a11y` rules are for HTML elements. `eslint-plugin-react-native-a11y` under oxlint `jsPlugins` missed bare images and every custom component, and three of its rules check props React Native removed. Four ways were weighed: native tangle rules over tree-sitter (picked), the plugin through oxlint `jsPlugins`, GritQL patterns, and judging by element name alone.

## Finding
Four native rules in `crates/tangle-a11y` (`a11y-pressable-role-or-label`, `a11y-valid-role`, `a11y-image-description`, `a11y-text-input-label`) judge an element only when its name is bound in the file to a `react-native` export, or when the repository names it in `components` (`pressable` / `image` / `text-input`; given on any of the four rules, it applies to all). React Native's binding wins over `components`. Judging by name alone was rejected: `react-native-svg`'s `Image` and react-native-paper's `TextInput` would be false findings. With no dependency gate, a repository with no React Native code pays only a text prefilter.

Measured before release on three repositories: the default gave no false finding. Naming the Tamagui apps' own `Button` wrappers as pressables gave 165 and 90 findings, all false, because those wrappers set `role` themselves. The fix chosen was guidance (name only components that set no role or label of their own), not a fourth kind for self-labelling components, which was weighed and left out on scope.

## Implications
- A named component is judged as if it passes its props to a bare React Native element. tangle does not read a wrapper's source. A wrapper that labels itself must stay out of `components` or be exempted.
- Matching is by name as written: an aliased import of a named component is not matched, and an import through a re-export barrel is not followed.
- Anything tangle cannot read as a literal (a spread, an expression value, a broken tag) is left unjudged, never reported.

## Related
- [[2026-12-25-decision-every-rule-runs-at-a-strict-default]] — the rules ship on at `error`, with the default measured first
- [[2027-01-01-constraint-react-native-a11y-semantics-the-rules-rest-on]] — the runtime facts behind the checks
