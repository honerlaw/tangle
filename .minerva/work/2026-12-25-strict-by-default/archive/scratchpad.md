# Scratchpad: strict-by-default

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-25
- [reviewed — folded] scope check: one unit, one PR; files named by path, legacy .eslintrc dropped, .minerva skipped, surfaces listed (tier: reviewer — scrutiny: interface change, blast radius; parallel wave)
- [rechecked — residual folded] scope check: F1 high (zero-config run errors when default skips leave nothing) accepted and fixed; F2 records off-switch → fixed `.minerva/` name; F3-F5 folded. F1 did not go to the Adjudicator: nobody disputed it, and the restarted whole-proposal review checked the fix
- [reviewed — folded] approach selection: defaults in the rules plus conventions in core, over `tangle init` and a preset key; resolver hook, Workers, eslint outcomes folded (tier: reviewer — scrutiny: knowledge tension, interface change; parallel wave)
- [rechecked — residual folded] approach selection: same F1, handled as above; price of new entries recorded, criterion 6 restored
- [reviewed — folded] whole-proposal (restart): first-wave review stale (a fold rewrote Success criteria), its points merged; restarted Skeptic found index-only repo contradiction, eslint section, upgrade path; folded (tier: reviewer; parallel wave restart)
- [rechecked — clean] whole-proposal: C1-C7 addressed; two low notes folded (price list; an eslint section keeps its roots)

## Work notes
- Measured with an empty config (4.0.0 all rules on → now): unused-file seekless 813 → 130, tryanllm 148 → 0, lorestrom 380 → 78 (all in tooling/lint-fixtures); totals 1,920 → 1,161, 155 → 0, 412 → 95. A seeded sample of 40 of seekless's 130: hand-run `src/scripts`, `*.unit.ts` tests, lint fixtures, paths built at run time, dead code; no framework, config or deploy false alarm.
- Two import cycles appeared (config ↔ exempt, lang-typescript lib ↔ outside) and were broken by moving the reason check to `core::reason` and the session to `session.rs`; `normalize` had two copies, now one in core.
- Found by measuring, beyond the proposal's list: a package.json field named after a dependency (`lint-staged`) credits it; a types-only global script is an entry; commands inside tool-config strings; `python -c "from x import y"` in a Dockerfile; SvelteKit/Nuxt aliases (their generated tsconfig is not in a checkout).
- tangle's own tangle.toml lost its rule sections: it runs at the defaults, 62 more findings baselined.
- `mdbook` is not installed: the docs build was not run locally, the pull request builds it.
- Review round 1: Verifier `revise` (criteria 2 and 6) → replan; code review 9 confirmed defects, all FIX, all fixed with tests or a timing: 27,000 files 44.7 s → 1.6 s, 400 packages 9.9 s → 0.35 s. `outside.rs` split into `outside.rs`, `tool_config.rs`, `lookup.rs`. Remeasured: seekless 1,159, tryanllm 0, lorestrom 94.
- [reviewed — folded] new-plan acceptance: Skeptic `revise`, four concerns, all folded (`input` only for bundlers, `*` inside one directory, extensionless `new Worker`, keys only under plugins/presets) (tier: reviewer — floor)
- [verified — revise] completion round 2: criteria 1-5 and 7 met; 6 lacked a docs line for a bundled workspace package's dependency (`fractional-indexing` in lorestrom) and `buf.gen.yaml` plugins; added
- Review round 2: 10 confirmed defects, all FIX, all fixed with tests; a chain of 1,500 Python packages 49.7 s → 1.2 s. Numbers unchanged (1,159 / 0 / 94)
- [verified — criteria met] completion round 3: all seven met; verdict `revise` for three regressions and three gaps in the round 2 fixes, all FIX, all fixed; its own fixtures (`e k l l2 a`) now give the expected result, and `sass` for `.scss` files was added. No fourth round: no criterion was open and each fix has a test
- [solo] triage: every confirmed finding of the three rounds → FIX; no TODO deferred
- [solo] partition: PROMOTE two decisions (strict default; what runs a file); MERGE the as-built B into the proposal; DISCARD the rest
