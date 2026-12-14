# What tangle's strict tsc finds in tryanllm, seekless and lorestrom

**Date**: 2026-12-14
**Type**: reference
**Theme**: adoption
**Summary**: Phase 2 adoption on scratch copies: none of the three has Rust or a clippy/rustfmt config; tsc's forced flags add 2 / 4,818 / 0 findings (seekless dominated by noUncheckedIndexedAccess and noPropertyAccessFromIndexSignature), and a seekless warm check is unchanged in time
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 2; see git history if the worktree has been cleaned up)

## Context
Phase 2 forces tsc's strict flags and gives clippy and rustfmt configs that tangle writes. It was
measured on the Phase 1 scratch copies (tryanllm 47f328c, seekless a2e8ee25c, lorestrom 0cf6261),
comparing the Phase 1 binary with the Phase 2 binary.

## Finding
**Mapping.** No repository has a `Cargo.toml`, `clippy.toml` or `rustfmt.toml`, so clippy and
rustfmt had nothing to port. Only tryanllm enabled `[external.tsc]` before. seekless and lorestrom
got one listing the projects their own `typecheck` scripts check. lorestrom's `apps/app` is left
out, because its types come from `pnpm typegen`.

**Counts** (tsc findings, `--no-baseline`):

| Repository | Phase 1 | Phase 2 | Top new codes |
|---|---|---|---|
| tryanllm | 0 | 2 | TS4111 (noPropertyAccessFromIndexSignature) |
| seekless | 344 | 5,162 | TS18048 2,159 and TS2532 426 (noUncheckedIndexedAccess), TS4111 2,000 |
| lorestrom | run error | 0 | — |

- lorestrom's `tsconfig.base.json` already sets every flag tangle forces, and TypeScript 6.0.3
  accepts them all.
- The Phase 1 binary could not run lorestrom's tsc at all:
  [[2026-12-14-bug-pnpm-writes-bin-shims-where-the-package-is-not-installed]].
- seekless's 344 Phase 1 findings were identical under both binaries. They are stale-build noise in
  the scratch copy (TS2305 against built `dist/`).
- After re-baselining, all three check clean, with no run error and `external-config` clean.
  seekless's baseline is 122,851 findings (16.5 MB).

**Performance.** seekless warm, with Biome, Ruff, ty and tsc, over 7 alternating Phase 1/Phase 2
pairs, starting at a 1-minute load average of 3.23. The median was 18.80 s for Phase 1 and 19.09 s
for Phase 2 (+1.5%); the median per-pair ratio was 0.98. tsc dominates the wall time, and the flags
do not change its cost. The load average rose to about 25 during the run, so the absolute times
vary widely, but each pair ran back to back.

## Implications
- `noUncheckedIndexedAccess` and `noPropertyAccessFromIndexSignature` account for nearly all new
  findings. They are real (an unchecked index is a possibly-undefined value), but adopting them is
  mostly baselining.
- A repository that already runs a strict base config, like lorestrom, adopts Phase 2 at no cost.

## Related
- [[2026-12-14-reference-strict-linter-adoption-in-tryanllm-seekless-lorestrom]] — the Phase 1 measurement on the same copies
