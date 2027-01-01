# Scratchpad: expo-framework-exemptions

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [escalated to user] intake open-issue match: not asked — the seed itself is issue #29, so adoption is the user's own choice; `**Closes**: #29` recorded (no escalation counted)
- [reviewed — clean] scope check: one unit, one PR, no phases (tier: reviewer — not single-surface; scrutiny: ambiguity (three subsystems) could not be ruled out; parallel wave). Skeptic: ambiguity does not hold; noted non-blocking: name the tool-config widening in the PR, commit item 1 last
- [reviewed — folded] approach: item 1 A (Biome overrides from Conventions shapes, run + synced), item 2 A (drop EXPO_PUBLIC dot reads after Biome), item 3 A (app.json key table); rejected 1B post-parse drop (editor divergence), 1C exact paths (sync churn), 2B rules off in Expo packages, 2C GritQL, 3B dependency-naming exemption, 3C credit whenever expo declared (tier: reviewer — scrutiny: existing interface change, knowledge tension, ambiguity; parallel wave). Folded C2 (every synced biome.jsonc goes stale on upgrade → upgrade note says `tangle sync`, minor release) as a missed integration risk, and C1 (routed exact paths re-create the sync churn) — dropped routed files; also folded C3 precision-loss docs, C5 write operators, C6 nearest package only, C7 load delegates to the new constructor
- [rechecked — residual folded] approach: fold-audit accepted; C4 partially (size bound unstated) — bound written into success criteria; new low concerns (accessor vs dictates drift, routed-file case) folded as criteria
- [reviewed — clean] whole-proposal: Skeptic accept (tier: reviewer — not provably small; parallel wave; first-wave result kept: approach pick, scope and Goal/criteria unchanged by the approach fold). Non-blocking clarifications applied: shared EXAMPLES table, one package per row, EXPO filter edge-case unit tests, EXCLUSION_KINDS "six" comment
