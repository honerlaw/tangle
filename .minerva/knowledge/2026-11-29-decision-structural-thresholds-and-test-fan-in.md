# Structural rule definitions, calibrated thresholds, and test importers

**Date**: 2026-11-29
**Type**: decision
**Theme**: structural-rules
**Summary**: Coupling/barrel/hotspot defaults sit above p99.9 on a 17k-module repo; test files do not count toward fan-in
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
The structural rules default to severity error, so their thresholds decide whether tangle is usable
out of the box. They were calibrated on the user's TypeScript + Python monorepo (16,889 modules,
57.8k edges) with `tangle metrics`.

## Decision
- `coupling`: fan-out > 40 (p99.9 = 27, max 90); god module = fan-in ≥ 30 **and** fan-out ≥ 20.
- `barrel-fan-out`: > 30 modules reached through a facade (only one module there exceeded 3).
- `hotspots`: complexity ≥ 25 (≈ p99) **and** complexity × (fan-in + fan-out) > 2000. The complexity
  gate exists because the raw product ranks trivial, widely imported modules highest (a DB client
  with complexity 4 and fan-in 1,137).
- Complexity per file: each branch node adds 1 + nesting; `else if`/`elif` continue a chain rather
  than nest (a 10-link chain scored 55 before, now 10 like a `switch`).
- **Fan-in excludes test-file importers** (`tests` globs, defaults cover `tests/`, `__tests__/`,
  `*.test.*`, `*.spec.*`, `test_*.py`, `*_test.py`, `conftest.py`). The Verifier found a "god module"
  with 29 of its 32 importers in tests, and hotspots inflated the same way. Tests are still analyzed
  for cycles.
- Result on the calibration repo: 12 structural findings, each a genuine outlier by its metric.

## Consequences
- One flagged hotspot there (a declarative Prometheus metrics registry: module-level loops × 206
  importers) is accurate by the metric but low-actionability; a file-level score cannot tell
  registration loops from logic. It is accepted by the baseline.
- Thresholds are tuned to one repo; `tangle metrics` prints the distributions to retune elsewhere.

## Related
- [[2026-11-29-decision-baseline-matching-for-cycles-and-metrics]] — how these findings are baselined
