# Scratchpad: 2026-12-31-own-oxlint-type-aware

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [reviewed — clean] scope check: one unit, one PR; noted main.rs strings, the docs-sync file map and the foreign-config wording (tier: reviewer — scrutiny: overlooked scope surface; parallel wave)
- [reviewed — folded] approach: own oxlint + tsgolint; C1 tsgolint never saw tangle's forced tsc flags -> flags injected through source_overrides, C2 headless alternative weighed, C3 gate moved to TypeScript 6, C4 import-only files documented (tier: reviewer — scrutiny: ambiguity of the version gate, knowledge tension; parallel wave)
- [rechecked — escalated] approach: C1, C2, F1 (duplicate source_overrides key), F2 (noEmit breaks composite references) -> Adjudicator
- [adjudicated — escalated] approach: C2 resolved; C1, F1, F2 unresolved -> user
- [escalated to user] approach: how tsgolint gets the strict flags — user chose the corrected injection (replace the null key; noEmit except on composite projects)
- [reviewed — folded] whole-proposal (restart after the approach fold): C1 uninstalled dependencies give false findings -> the install check tsc makes; C2 *.min.* files; C3 sync overwrites a repository's .oxlintrc.json -> upgrade notes; C4 criterion wording (tier: reviewer — scrutiny: existing interface change, criteria; the first wave's result was stale)
- [rechecked — residual folded] whole-proposal: C2 partially (`-min.` and `_min.` names too; non-blocking, a name pattern) and F1 (one not-evaluated finding per tool, not per project; wording) — folded
- [reviewed — revise] completion: criterion 7 unmet (directives outside a project's directory), criterion 4's composite clause untested -> replan (tier: Verifier)
- [reviewed — clean] new-plan acceptance: two non-blocking concerns folded (directory scope kept beside the handed files; only the --only name check changes) (tier: reviewer — floor)
- [reviewed — clean] completion after replan: all 10 criteria and 6 replan items met (tier: Verifier)
- [solo] review triage: 8 findings over two reviews, all FIX; the last four stay inside the approach, so no second replan (tier: solo — each reproduced, one clear disposition)
- [solo] promote partition: 2 decisions, 1 reference; tsc's `@ts-ignore` scope gap is a standing fact in the reference (older, and tangle has no file list for tsc); no TODOs

## Work notes
- Rebased onto origin/main c8a6f90 (5.2.1) before any code: #31 (two-document pnpm lockfiles) fixes what the version gate reads.
- The injection script lives in tangle's cache (content-addressed, like the run configs), not the scratch directory: a temporary directory may be mounted noexec. It is constant; the run's tsconfig map is a scratch file named by an environment variable.
- Criterion 6 ("with tsc on"): in a full run with tsc on, tsc's own "not installed" run error ends the run first, as it always has, so the oxlint finding is what `--only oxlint` or a switched-off tsc shows. Not load-bearing: no false finding in either case, and the run never passes.
- Measured glob semantics: oxlint `overrides.files` without a slash matches at any depth (anchor with `./`); `ignorePatterns` is gitignore style (anchor with `/`, `./` matches nothing).
- oxlint exits with text, no JSON, when tsgolint refuses a request: read as Unavailable, which ends the run.
- `tools.rs` was one dependent from its hotspot limit: path helpers moved to `paths.rs`, tsconfig reading to `tsconfig.rs`. Baseline lowered by 18 entries (pin-tools.py typed, `render` split).
- A plain oxlint reads the .gitignore files above it, so the parity test makes its fixture a git repository.
- Measured read only on a large TypeScript 7 monorepo: over 10,000 files, two command lines, about 16 s, 2.5 GB.
- docs-sync: README, native.md, upgrading.md, editors.md, exemptions.md, how-a-run-executes.md, outside.md, cli.md, install.md, introduction.md; mdbook 0.5.4 builds.
