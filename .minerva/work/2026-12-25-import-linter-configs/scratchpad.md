# Scratchpad: import-linter-configs

## Decisions 2026-12-25
- [reviewed — folded] scope check: one unit, one PR; added `.editorconfig`, inherited configs, more "not read" rows, criterion 3 wording (tier: reviewer — not provably small, scrutiny: ambiguity; parallel wave)
- [rechecked — residual folded] scope check: C1–C4 addressed; new concern on how a base merges judged an approach matter, not scope: folded into the draft, which the whole-proposal restart reviewed
- [reviewed — folded] approach: A (sorted import) kept over pass-through, tool migrators, docs only; glob rule narrowed to provably equal shapes, repository-wide ignores not carried (precedent), rules tangle leaves off are "already so" (tier: reviewer — scrutiny: ambiguity, knowledge tension; parallel wave)
- [rechecked — escalated] approach: F1 base patterns' directory, F2 base rule-offs a child replaced, F3 renamed Biome rules → Adjudicator
- [adjudicated — escalated] approach: F1–F3 unresolved → user
- [escalated to user] approach: a base gives style and facts, its rule-offs are only listed; a rule name the pinned Biome does not know is reported, no rename list
- [reviewed — folded] whole-proposal (restart): criteria rewritten by the folds above; overrides that subtract files carry nothing, classes for nested/format/group switches, per-rule row count (tier: reviewer; parallel wave restart)
- [rechecked — residual folded] whole-proposal: C1–C5 addressed; restored the refusal of Ruff `!` patterns that a rewording had dropped, and refused directory entries of `[format] exclude`
- [reviewed — folded] completion verification: Verifier said revise; criteria 2, 3 and 8 unmet on bases named like configs, spellings of "everywhere" and empty lists (tier: reviewer floor; goes to replan)
- [reviewed — folded] new-plan acceptance: Skeptic accepted with 4 non-blocking concerns; C1 (precedence wording), C3 (per rule across entries) and C4 (all script extensions) folded, C2 already held and is now tested (tier: reviewer floor)
- [solo] review triage: 15 findings, 14 FIX, 1 part IGNORE (a Ruff code of the right shape that no rule has: `suppression-unused` names it); none had two defensible dispositions
- [reviewed — folded] completion verification, round 2: Verifier met 9 of 10; criterion 8 failed on one slip against replan item 2 (Python and script files counted for both tools), fixed as the plan already said, so no second replan (tier: reviewer floor)
- [solo] review triage, round 2: 10 findings, all reproduced, 10 FIX; none load-bearing or with two defensible dispositions
- [reviewed — folded] completion verification, round 3: Verifier met 9 of 10; criterion 6 failed where a nested Biome config suppressed Prettier's defaults for the root; a defect against the approved precedence, fixed, no replan (tier: reviewer floor)
- [solo] review triage, round 3: 8 findings and 4 observations, all reproduced or read, 12 FIX; none load-bearing or with two defensible dispositions
- [reviewed — folded] completion verification, round 4: Verifier met 9 of 10; criterion 6 failed on Prettier's config lookup and `.editorconfig` reading; both rewritten from Prettier's source, a defect against the approved design, no replan (tier: reviewer floor)
- [solo] review triage, round 4: 5 findings and 6 observations; 9 FIX, 2 IGNORE (comments move among interleaved dotted keys of a multi-line inline table, where toml_edit regroups them and none is lost; a repository path containing `**`, which predates this unit)
- [reviewed — folded] completion verification, round 5: Verifier met 8 of 10; criterion 10 failed on a racy test added in round 4, criterion 6 on `.editorconfig` sections, syntax and pnpm catalogs; a defect against the approved design, no replan (tier: reviewer floor)
- [solo] review triage, round 5: 7 findings, all FIX; 1 observation IGNORE (`max_line_length = off` stays not carried: Biome has no such value)
- [reviewed — folded] completion verification, round 6: Verifier met 8 of 10; criterion 2 failed on rule lists given one row, criterion 6 on quoted numbers, `.prettierignore` and `endOfLine: auto`; defects against the approved design, no replan (tier: reviewer floor)
- [solo] review triage, round 6: 9 findings and 3 observations; 11 FIX, 1 IGNORE (Biome matches an empty brace choice to fewer files; documented in importing.md)
- [reviewed — folded] completion verification, round 7: Verifier met 9 of 10; criterion 6 failed on `jsxBracketSameLine`, which Prettier ignores since 2.4; a defect, no replan (tier: reviewer floor)
- [solo] review triage, round 7: 7 findings, all FIX; the first was a silent loosening added in round 6 (`TCH006` exempted as `TC006`, another rule), now a table of 45 codes the pinned Ruff is asked about in a test
- [reviewed — folded] completion verification, round 8: Verifier met 9 of 10; criterion 6 failed on Prettier 2.0-2.3's `jsxBracketSameLine` and on rows saying Biome lacks options it has; defects, no replan. Criterion 6 now says what it always assumed: an option tangle has no key for is reported, as new tangle.toml keys (`attributePosition`, `operatorLinebreak`) are outside the approved scope (tier: reviewer floor)
- [solo] review triage, round 8: 7 findings, all FIX; about 1,250 written exemptions were compared with the original tools' findings and none was wider
- [reviewed — folded] completion verification, round 9: Verifier met 9 of 10; criterion 6 failed where the root manifest names Prettier and the only config is beneath it (the defaults won); a defect. The rewording of criterion 6 was judged honest and is now in replan.md (tier: reviewer floor)
- [solo] review triage, round 9: 8 findings, all FIX; none about exemptions
- [reviewed — accepted] completion verification, round 10: Verifier met 10 of 10 (CI not run); its observation on Ruff's `src` (called already so for directories tangle does not look in) is fixed (tier: reviewer floor)
- [solo] review triage, round 10: 6 findings, all FIX, two of them wrong values; nested `.editorconfig`s now count setting by setting, as Prettier merges them, and the comparison with Prettier generates them. The code changed, so verification and review run again
- [reviewed — revise] completion verification, round 11: criterion 6 not met; a nested `.editorconfig` that only repeats the root's settings (or Prettier's default) erased them, a regression of round 10's fix (tier: reviewer floor)
- [solo] review triage, round 11: 5 findings, all FIX, with the same cause: options were compared by name. Each script's style now comes from the root and nested keys merged, and is compared by value. Scripts under a nested `root = true` now count in the vote, as the docs say; a test that expected otherwise was changed
- [reviewed — revise] completion verification, round 12: 9 of 10 met; criterion 6 failed on two spellings Prettier reads otherwise (`quote_type = SINGLE`, `indent_style = unset` with `indent_size = tab`), both fixed (tier: reviewer floor)
- [solo] review triage, round 12: 4 findings, all FIX; one was a regression of round 11's fix (the root was read through a script a nested file is above). The comparison with Prettier now generates layouts of many scripts and odd spellings, about 1,500 with no difference, so the vote is checked by Prettier and not by review alone
- [reviewed — revise] completion verification, round 13: 9 of 10 met; criterion 6 failed on four rare spellings (`tab_width = unset`, `indent_size = 0`, `indent_style = tabs` with `indent_size = tab`, odd `root` lines), all fixed by following Prettier's own conversion for each version (tier: reviewer floor)
- [solo] review triage, round 13: 7 findings, all FIX; four were regressions of round 12's fix, for want of a sound design: the root file was read through one script that stood for all. Now each script's whole style is worked out as its formatter does (`vote.rs`), and every setting is weighed by value against the most common one. New comparisons: 669 generated layouts with the pinned Biome, no difference; 711 odd spellings with three Prettiers, 19 differences, all values Biome cannot take (or `4.0`), all reported

## Work notes

- The comparison test against the pinned tools found a real widening: Ruff reads `./gen.py` as the file beside the config, `gen.py` as any file of that name. `scope.rs` now tells them apart.
- Biome's `--only` makes it ignore the config's rule-offs, so the comparison test turns `recommended` off instead. ty refuses a pattern with braces.
- tangle's own `cycle-runtime` caught a 19-module cycle in `import/`: shared types moved to `found.rs`, places to `places.rs`.
- Report rows with the same outcome are grouped: seekless's biome.json gave a page of "every rule tangle runs is an error".
- Checked: 321 tests pass with `TANGLE_FETCH_TESTS=1`, `tangle check .` clean with the baseline untouched, dry runs on copies of three real repositories.
- Compared with `prettier.resolveConfig` on about 1,170 generated layouts (Prettier 1.19, 2.8, 3.10): what is left differs only where Prettier 2 and 3 disagree on contradictory `.editorconfig` keys, or where Prettier 1 ignores a `.cjs` config.
- Prettier takes `indent_size` only with `indent_style = space`; Biome 2.6.11 takes only `indent_size`, and neither `tab_width` nor `quote_type`.
- `.editorconfig` syntax: Prettier 1 and 2 take inline comments and `:`; Prettier 3 and Biome ignore the whole file over either. Sections are matched against the repository's scripts, and the set of sections most of them share decides.
- The comparison with `prettier.resolveConfig` now covers odd syntax, path sections and version ranges: what differs is Prettier 1 beside a `.cjs` config, where nothing is written and the row says why.
