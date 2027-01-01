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
- [reviewed — clean] completion verification (first pass): Verifier revise — criterion 6 bound one short (unmet); also reproduced the import routed-file defect. Code review (provisional) found the nested-package bug. → Phase 2.5 (tier: reviewer floor, Verifier)
- [reviewed — folded] new-plan acceptance (replan 2027-01-01): Skeptic accept; folded C1 (import quantified over JS/TS files only, literal separator, .css in fixture) as a criterion the plan would otherwise fail, C2 (criterion 5 JS/TS only), C3 (importing docs exception) (tier: reviewer floor)
- [rechecked — residual folded] new-plan acceptance: fold-audit accepted; residual low — docs qualifier "only app/routes.ts names (outside the framework's own route shapes)" folded

- Biome reads an override's `includes` relative to the config file's directory, not the cwd: with `--config-path` in tangle's cache dir, relative globs applied to nothing (the approach Skeptic's "resolves relative to the working directory" was wrong; caught only by the real-Biome integration test). The run config anchors every glob at the escaped absolute root (`biome::anchored`); the synced biome.jsonc sits at the root and keeps them relative. Routine implementation choice, not a divergence: the approach (overrides in both configs) stands.
- Biome 2.6.11 globs: `{a,b}` yes, nested `{}` no, `[...]` classes no (escape with `\[`), `**` matches zero dirs. `biome_globs` expands braces, spells `[0-9]` as `{0,…,9}`, appends `/*` after a trailing `**`, then `.{exts}`.
- Biome JSON `column` is 1-based in characters; noProcessEnv and noProcessGlobal both start at `process`.
- The frameworks example table moved to `tangle_core::frameworks::EXAMPLES` (module now pub); two rows added (Next `icon2` vs `icon.test`, Expo `app/(tabs)/[id].tsx`).
- This repository's own biome.jsonc went stale, as the upgrade note predicts; `tangle sync` rewrote it.
- `tangle import` would have written an exemption for a Biome per-path `noDefaultExport` off that is now `suppression-unused` (an Expo repo's `src/app/**` override). Fixed inside the approach: such an off is "already so" when every file its scope names is `Conventions::dictates` (`Scope::within`, `biome_override::dictated_only`); test `a_default_export_off_where_the_framework_loads_the_file_is_already_so`. Routine, not a divergence.
- docs-sync: native.md (kind row + "What a framework requires"), editors.md, rules/unused-code.md, importing.md, upgrading.md (To 6.1) and the matching README sections. TS4111 claim verified with real tsc (declared ProcessEnv name passes, undeclared is TS4111). mdbook not installed locally; CI builds it.
- Absorbed fix: `tangle import` treats a Biome per-path `noDefaultExport` off that covers only framework/tool-loaded files as already so (it would otherwise write a `suppression-unused` exemption on the first check after import).
- Criterion 6's formula was written as "+ 1"; the measured constant is "+ 2" (the root's own `*.config` glob and the `.rc` glob). The test asserts 40 × 3 + 2; proposal to be corrected at promote.

## Minerva audit 2026-12-31
- Spec fidelity: all three Approach items implemented as revised; routed-file carve-out, nearest-manifest scope and write operators as folded. Absorbed import fix in scope (outlet 0). Criterion 6 wording off by one constant (low).
- Knowledge compliance: useLiteralKeys invariant (run and synced configs alike) kept for noDefaultExport, with the documented EXPO_PUBLIC editor gap; 2026-12-25 unused-code entry's "each row needs a used file and an unused one beside it" kept (EXAMPLES rows are pairs, two added); 2026-12-26 "check a reimplementation against the tool itself" kept (real-Biome test over every row; it caught the config-relative includes).

## Decisions 2027-01-01
- [solo] review triage (three passes): every finding low, FIX or IGNORE by the absorbable-defect rule; no load-bearing finding after the replan (solo: triage default, all findings small and local)
- [solo] promote partition: PROMOTE — decision "a rule a framework requires off gives way only where it loads" and reference "how Biome reads override globs"; MERGE — replan, absorbed fixes and criterion amendments into `## Approach`; DISCARD — fixture lessons, the `tangle format` with no paths episode, test-flake noise; TODO — manifest-sections duplication has no failure scenario (deferral bar condition 1), discarded (solo: no entry has two defensible buckets)

## Work notes 2027-01-01 (replan)
- The override logic moved to `crates/tangle-external/src/dictated.rs` (`Dictated { overrides }`, `load`, `anchored`, `matcher`, `is_script`); `biome.rs` was near the file-length limit. `EXTENSIONS` now lives there (re-exported from `biome`) to keep the import graph acyclic.
- Each package with framework files gets its own override with `!<nested package>/**`; the tool-config override comes first. Mutation-checked: dropping the negation fails both `dictated::tests::a_package_inside_another_packages_framework_directory_is_judged_by_its_own` and the real-Biome `a_default_export_passes_only_where_a_framework_or_tool_loads_it`; counting non-script files fails the import test.
- Import fixture lesson: a package nested under a root that declares `expo-router` inherits it, so its `app/**` really is Expo Router's — the routed-file fixture has to sit beside the Expo package, not under it.
- The import message now uses `FRAMEWORK_REQUIREMENT.2` (code review low: the reason text was unread). `tangle format` no longer builds the overrides (code review low: the formatter never reads them).
- Code review lows kept as-is: a third copy of the manifest sections list in `expo.rs` and re-reading package.json per plan (small, bounded; noted for promote), `implied` had split `runs` from its doc comment — fixed.

## Review triage 2027-01-01
Code review (local-diff mode, fresh-context subagent) of the replan commit:
- FIX (low) — `biome.rs` plan filter and `format.rs` `is_biome` hand-write the EXTENSIONS check: use `dictated::is_script`.
- FIX (low) — `import.rs`: no import case for a package nested in another package's framework directory.
- IGNORE — one failed run of the import test, then 7 passes: the Verifier ran the same fixed-directory test concurrently in the same target dir; not reproducible alone.
- Absorbed fix: the EXPO_PUBLIC write check read only the finding's line, so `process.env.EXPO_PUBLIC_A` followed by `= "1"` on the next line was dropped as a read (Verifier second pass, reproduced). `inlined` now gets the text from the finding's line to the end of the file; the column and the preceding text stay on that line.
- Verifier second pass: accept (all 12 criteria, both earlier defects re-tested fixed with its own fixtures).
Code review of 4948fb5 (local-diff mode):
- FIX (low) — a `++`/`--` after a line break was read as a write (JS has no postfix across a line break); now skipped.
- FIX (low) — `delete`, prefix `++` or `.` on an earlier line was missed; `inlined_in` reads the text before the read across lines.
- FIX (low) — `keep`'s line offset had no unit test past line 1; added CRLF, line 2/3 and no-trailing-newline cases.
