# Scratchpad: react-native-module-suffixes

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [user-directed] issue match: the run was seeded with #28 itself, so it is adopted without a question
- [reviewed — clean] scope check: one unit, one PR; noted that `if let Internal` sites are not compiler-flagged and that the out-of-scope list was understated, both written into the proposal (tier: reviewer — scrutiny: existing interface change, internal `Resolution` enum only; parallel wave)
- [reviewed — folded] approach: A kept over B and C; the written-out-suffix test also fired on an unsuffixed first match, globs grouped per import, by-hand match sites named, platform-only edges recorded as rejected (tier: reviewer — scrutiny: ambiguity; parallel wave)
- [rechecked — residual folded] approach: matched file is always a target, also when the list omits `""`
- [reviewed — clean] whole-proposal (restart): re-reviewed because the approach fold added success criteria; the stale first review's points (assets beside sources, `extends` arrays, workspace-package bases) were merged before it; four wording points folded (tier: reviewer — scrutiny: knowledge tension, does not hold; parallel wave restart)
- [reviewed — clean] completion verification: Verifier reproduced all 13 criteria and fuzzed 1,200 projects old against new with no difference (tier: reviewer floor)
- [solo] review triage: 5 FIX / 0 SUGGEST / 0 IGNORE (tier: default-solo row — each finding had a reproduced failure scenario and was small enough to absorb)
- [solo] replan check: none of the five changes the approach; referenced projects and the directory fallback extend items 1 and 3 (tier: no load-bearing divergence surfaced)
- [solo] promote partition: 1 PROMOTE (decision), 2 MERGE (extends fix, npm bases), rest DISCARD, 0 TODO (tier: default-solo row — no entry had two defensible buckets)

## Work notes
- `extends: "./tsconfig.base"` was read as `tsconfig.json` (`set_extension` replaced `.base`), so a base named that way was never inherited, for any option. Fixed here: the suffix list travels that way.
- None of `expo`, `@react-native/typescript-config`, `@tsconfig/react-native`, `expo-module-scripts` sets `moduleSuffixes` (packed and searched 2026-12-31).
- Old and new binaries give byte-identical `graph,unused` findings on five local TypeScript repositories without the option.

## Review triage 2026-12-31
1. high, FIX: nested `export *` barrels searched again per glob (300x300: 0.3 s to 15 s), share the misses
2. medium, FIX: `moduleSuffixes` in a referenced project ignored
3. low, FIX: `x.android.ts` beside `x/index.ts` reached only the file
4. low, FIX: a later `export *` dropped when only some variants of an earlier one have the name
5. low, FIX: workspace base by `tsconfig` field or directory not read
