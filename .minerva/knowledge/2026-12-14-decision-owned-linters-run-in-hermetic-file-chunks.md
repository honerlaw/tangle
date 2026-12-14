# tangle-owned linters run on explicit file chunks, Biome single-threaded and ty wide

**Date**: 2026-12-14
**Type**: decision
**Theme**: external-tools
**Summary**: Ruff and Biome get the workspace file list in chunks under `--config` from tangle's cache (hermetic, and nested configs are ignored); Biome runs single-threaded per 500-file chunk, ty as one multi-threaded job
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 1; see git history if the worktree has been cleaned up)

## Context
Phase 1's performance criterion: on seekless, a warm check with the same tools must stay within
15% of the pre-phase time. Measured on 8 cores, at a2e8ee25c, with Biome, Ruff and ty enabled.
Before the phase, the repository's own installs and configs ran warm in 5.80 s, with 302
findings.

## Decision
- **Explicit file lists.** Ruff and Biome get the workspace's files, not a directory, under
  `--config` / `--config-path` pointing into `$TANGLE_CACHE/configs/<sha256>/`.
  - With explicit paths, Biome ignores a nested `biome.json`, even one that turns its linter off
    (`crates/tangle-cli/tests/owned.rs`).
  - Files go in chunks: one command line holding all 13,754 seekless paths fails with E2BIG.
- **Biome: 500-file chunks, `RAYON_NUM_THREADS=1`.**
  - Biome 2.6.11 has no `--threads` flag; it uses rayon.
  - Total Biome CPU is about 23 s in every arrangement tried, including the old install over its
    own narrower scope.
  - One multi-threaded process over the directory took 6.9 s wall; chunks of 250, 500, 1000 and
    2000 took 6.0–6.8 s.
- **ty: one job, uncapped.** With `TY_MAX_PARALLELISM=1` ty took 3.1 s and was the critical path;
  uncapped it takes 1.5 s.
- **tangle's own share.**
  - Handling 116k findings added about 1.8 s after the jobs finished.
  - Running the native-directive scan beside the pool, in parallel, recovered part of it; so did
    hex-encoding fingerprints without `format!` and indexing inline directives by file.

## Implications
- Result, on the final Phase 1 binary: a median of 6.48 s against 5.71 s, which is +13.5%, over 7
  alternating old/new pairs (the median per-pair ratio is +12.4%). The run started at a 1-minute load
  average of 3.36. It reports 117,172 findings (Ruff, ty and Biome) instead of 302. This is within the bound, but close
  to it. An earlier single measurement, taken before the Ruff 0.17 format-parser fix and the Biome
  domain-severity fix, was 6.61 s against 5.80 s.
- Most of the remaining gap is in tangle, and grows with the number of findings: exemption
  matching, fingerprints and JSON.
- ty runs wide inside the pool, against
  [[2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool]]. It is a single
  job that finishes last, and measurement favoured it.

## Related
- [[2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool]] — the rule this refines for owned tools
- [[2026-12-14-reference-strict-linter-adoption-in-tryanllm-seekless-lorestrom]] — the adoption these timings come from
