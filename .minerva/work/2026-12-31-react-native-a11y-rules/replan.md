# Replan: 2026-12-31-react-native-a11y-rules

## 2026-12-31 — the measurement criterion judges the default; `components` guidance names what not to list

**Original plan**
- Success criterion: "Measurements records, for the three repositories it names (both runs of each Tamagui app), each rule's finding count and a hand verdict on each finding, with no false finding left unfixed. A finding read as false is fixed in the rule before ship, or the rule's default is changed and the change recorded."
- Docs criterion: README and `docs/src` describe "`components` and its two limits" (an aliased import is not matched; a same-named component elsewhere is judged).
- Approach: "A component named in `components` is judged as if it passes its props to a bare React Native element; a wrapper that labels itself internally is a finding tangle cannot see past, exempted or left out of `components`. The docs say so."

**What changed**
The measurements ran. The default runs gave no false finding on seekless, lorestrom and vital. The runs with `components = { Button = "pressable", Image = "image" }` gave 165 (seekless) and 90 (lorestrom) `a11y-pressable-role-or-label` findings. All of them are false about the apps, because Tamagui's `Button` sets `role: "button"` itself (`@tamagui/button/dist/esm/Button.mjs:26`). This is the limit the Approach already documents. The criterion allows two remedies and neither fits. The default has no false finding to change. The rule cannot see a role set inside a wrapper without reading the wrapper's source, which tangle does not do for any rule.

I weighed a rule-level alternative: a fourth kind for a component that sets its own role (`Button = "button-with-role"`). It would be judged by `a11y-valid-role`, and it would need a label only when it holds no text or element children, the icon-only case. For a Tamagui-style `Button` that is strictly more checking than guidance, which leaves such a component unchecked. I rejected it on scope, not on merit. It is a new config surface and a new kind, with its own semantics for what children name an element, in a unit already shipping four rules. The issue asks for none of it. If a repository wants it, it is a follow-up.

**New plan**
- The measurement criterion becomes: "Measurements records, for the three repositories it names (both runs of each Tamagui app), each rule's finding count and a hand verdict on each finding. Under the default configuration no finding is false: a finding read as false there is fixed in the rule before ship. Findings from a component named in `components` count as the documented limit only when the component's source is shown to set the role or label itself, with the path and line cited. Any other false finding under `components` is fixed in the rule."
- The docs criterion becomes: README and `docs/src` describe "`components`, its two matching limits, and the rule to name only components that set no role or label of their own, with Tamagui's `Button` as the example not to list". No docs example lists Tamagui's `Button` in `components`. The integration test's `Button = "pressable"` stands for the issue's own custom `Button`, which is a test fixture, not a recommendation.
- The Measurements verdict in `proposal.md` is corrected. It names the rejected fourth kind and why, in place of "No rule change removes that without reading the component's source". It also says the `Image = "image"` runs judged nothing: neither app renders Tamagui's `Image`.
- Nothing else changes: no rule change, no new kind.
