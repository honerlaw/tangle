# Biome's useLiteralKeys gives way to tsc's index-signature flag

**Date**: 2026-12-14
**Type**: decision
**Theme**: external-tools
**Summary**: whenever tsc runs, tangle turns Biome's `useLiteralKeys` off (kind *contradiction*), because tsc's forced `--noPropertyAccessFromIndexSignature` rejects `env.KEY` and the rule rejects `env["KEY"]`; tangle never forces two rules that together reject every way of writing the same code
**Context**: .minerva/work/2026-12-14-format-and-index-access (see git history if the worktree has been cleaned up)

## Context
tangle 2.0 forces `--noPropertyAccessFromIndexSignature` on every tsc run (`TSC_STRICT` in
`crates/tangle-external/src/tools.rs`), and since 1.0 Biome runs every stable rule, including
`lint/complexity/useLiteralKeys`. On an index-signature type such as `process.env`, tsc rejects
`env.KEY` (TS4111) and Biome rejects `env["KEY"]`. Only destructuring
(`const { DATABASE_URL: url } = process.env`) passed both, which tryanllm's adoption had to
write into `packages/config/src/load-env.ts`.

## Decision
- **The invariant.** tangle never forces two rules that together reject every way of writing the
  same code. When two forced rules contradict, one gives way, and the exclusion names the other.
- **useLiteralKeys gives way, only where tsc runs.** `biome::CONTRADICTS_TSC` is off whenever
  the detection-resolved config has `[external.tsc]` (configured or detected, not switched off by
  a cited `enabled = false`), in the run config and in the synced `biome.jsonc` alike. That
  decision is read from the resolved config, never from `--only`, so `check --only biome` runs
  the same config. Where tsc does not run, the rule stays on at error.
- **Why this one.** The tsc flag reads the type: a dotted name on an index-signature type looks
  like a declared property, and the flag makes the reader see it is a lookup that may miss.
  `useLiteralKeys` is syntactic style. Keeping the type-aware rule and dropping the style rule
  only where they clash keeps the most checking.
- **Rejected.**
  - *A: stop forcing `--noPropertyAccessFromIndexSignature`.* This keeps Biome's rule, but loses
    the type-aware signal everywhere.
  - *B: exclude `useLiteralKeys` always.* This drops the rule in repositories without tsc, where
    nothing contradicts it.
  - *D: turn the rule off only for files inside tsc projects*, through Biome `overrides` built
    from each tsconfig's file set. This is the most precise, but the Biome config writer and the
    synced `biome.jsonc` would then have to resolve tsconfig include and exclude.
- **Accepted precision loss.** The switch is repository-wide: a file outside every tsc project
  (a script, a `.js` config) loses the rule too.

## Implications
- Read an index-signature property as `env["KEY"]`. A repository that baselined
  `biome/lint/complexity/useLiteralKeys` entries while tsc ran sees them as stale on upgrade
  (tangle 3.1) and runs `tangle baseline --lower` once.
- A unit test in `biome.rs` fails if `TSC_STRICT` stops passing the flag while the exclusion
  remains. The integration test `tsc_and_biome_never_both_reject_an_index_signature_read`
  (`crates/tangle-cli/tests/native.rs`) runs real tsc and the pinned Biome on both spellings.
- Any future forced flag or newly enabled rule should be checked against this invariant. A
  contradiction is an exclusion of kind *contradiction* that names the other rule.

## Related
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — the strictest-coherent-setting policy this refines
- [[2026-12-14-reference-strict-tsc-adoption-in-tryanllm-seekless-lorestrom]] — where TS4111 findings were measured
