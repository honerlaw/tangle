# Scratchpad: expo-framework-exemptions

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [solo] intake open-issue match: no question — the seed itself is issue #29, so adoption is the user's own choice; `**Closes**: #29` recorded (no escalation counted)
- [reviewed — clean] scope check: one unit, one PR, no phases (tier: reviewer — not single-surface; scrutiny: ambiguity (three subsystems) could not be ruled out; parallel wave). Skeptic: ambiguity does not hold; noted non-blocking: name the tool-config widening in the PR, commit item 1 last
- [reviewed — folded] approach: item 1 A (Biome overrides from Conventions shapes, run + synced), item 2 A (drop EXPO_PUBLIC dot reads after Biome), item 3 A (app.json key table); rejected 1B post-parse drop (editor divergence), 1C exact paths (sync churn), 2B rules off in Expo packages, 2C GritQL, 3B dependency-naming exemption, 3C credit whenever expo declared (tier: reviewer — scrutiny: existing interface change, knowledge tension, ambiguity; parallel wave). Folded C2 (every synced biome.jsonc goes stale on upgrade → upgrade note says `tangle sync`, minor release) as a missed integration risk, and C1 (routed exact paths re-create the sync churn) — dropped routed files; also folded C3 precision-loss docs, C5 write operators, C6 nearest package only, C7 load delegates to the new constructor
- [rechecked — residual folded] approach: fold-audit accepted; C4 partially (size bound unstated) — bound written into success criteria; new low concerns (accessor vs dictates drift, routed-file case) folded as criteria
- [reviewed — clean] whole-proposal: Skeptic accept (tier: reviewer — not provably small; parallel wave; first-wave result kept: approach pick, scope and Goal/criteria unchanged by the approach fold). Non-blocking clarifications applied: shared EXAMPLES table, one package per row, EXPO filter edge-case unit tests, EXCLUSION_KINDS "six" comment

## Work notes
- Biome reads an override's `includes` relative to the config file's directory, not the cwd: with `--config-path` in tangle's cache dir, relative globs applied to nothing (the approach Skeptic's "resolves relative to the working directory" was wrong; caught only by the real-Biome integration test). The run config anchors every glob at the escaped absolute root (`biome::anchored`); the synced biome.jsonc sits at the root and keeps them relative. Routine implementation choice, not a divergence: the approach (overrides in both configs) stands.
- Biome 2.6.11 globs: `{a,b}` yes, nested `{}` no, `[...]` classes no (escape with `\[`), `**` matches zero dirs. `biome_globs` expands braces, spells `[0-9]` as `{0,…,9}`, appends `/*` after a trailing `**`, then `.{exts}`.
- Biome JSON `column` is 1-based in characters; noProcessEnv and noProcessGlobal both start at `process`.
- The frameworks example table moved to `tangle_core::frameworks::EXAMPLES` (module now pub); two rows added (Next `icon2` vs `icon.test`, Expo `app/(tabs)/[id].tsx`).
- This repository's own biome.jsonc went stale, as the upgrade note predicts; `tangle sync` rewrote it.
- `tangle import` would have written an exemption for a Biome per-path `noDefaultExport` off that is now `suppression-unused` (an Expo repo's `src/app/**` override). Fixed inside the approach: such an off is "already so" when every file its scope names is `Conventions::dictates` (`Scope::within`, `biome_override::dictated_only`); test `a_default_export_off_where_the_framework_loads_the_file_is_already_so`. Routine, not a divergence.
- docs-sync: native.md (kind row + "What a framework requires"), editors.md, rules/unused-code.md, importing.md, upgrading.md (To 6.1) and the matching README sections. TS4111 claim verified with real tsc (declared ProcessEnv name passes, undeclared is TS4111). mdbook not installed locally; CI builds it.
