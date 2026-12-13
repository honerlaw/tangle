# tangle owns per-function cognitive complexity

**Date**: 2026-12-13
**Type**: decision
**Theme**: shape-rules
**Summary**: `cognitive-complexity` scores every function in TypeScript, JavaScript, Python and Rust inside tangle, reversing the conventions engine's "per-function lint stays in ESLint and Ruff" non-goal, so one gate holds the limit in every language
**Context**: .minerva/work/2026-12-13-complexity-unused-squawk (phase 1; see git history if the worktree has been cleaned up)

## Context
The conventions engine (2026-11-29) left per-function lint (`max-lines-per-function`, `complexity`,
`max-params`) to ESLint and Ruff, and the README said "Per-function complexity is a linter's job".
tryanllm's strict-static-analysis unit made tangle the single gate: anything tangle lacks becomes a
tangle feature rather than another configured tool. A per-function limit through ESLint would cover
TypeScript only, would be turned off by any inline `eslint-disable`, and would keep a second
baseline-less ratchet beside tangle's.

## Decision
- A shape rule, `cognitive-complexity`, off until its `[rules.cognitive-complexity]` section
  exists; options `paths`, `exclude`, `max` (default 15, sonarjs's and SonarQube's).
- It scores with sonarjs 4.2.2's per-function model in all three languages (see
  [[2026-12-13-decision-cognitive-complexity-follows-sonarjs-per-function-model]]).
- A finding's fingerprint is the file and the function's qualified name, never its line, and its
  metric is the score, so the exact ratchet holds each baselined function at its score: growth is
  worsened, shrinkage stale.
- The per-file complexity behind `hotspots` is unchanged; the two numbers measure different
  things and the README says so.

## Implications
- tangle enables the rule on itself at the default `max`; its 50 functions above 15 wait in
  `tangle-baseline.json`, the repository's first baseline.
- Other per-function limits (`max-params`, `max-lines-per-function`) stay out of tangle until a
  consumer needs them in a language ESLint does not reach.

## Related
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — the ratchet that holds each function at its score
- [[2026-12-01-pattern-read-a-lint-rules-exact-count-with-a-sentinel]] — the threshold-0 trick the parity run uses
