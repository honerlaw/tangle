# How tangle baselines match cycles and metric findings

**Date**: 2026-11-29
**Type**: decision
**Theme**: baselines
**Summary**: Cycles match by shared modules with kind ranking and growth-only worsening; metric findings worsen only by the module's own contribution
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
A baseline lets an existing repo adopt tangle: today's findings are accepted, CI fails only on new
or worsened ones. A cycle's fingerprint is its sorted member set, so any change to the cycle changes
the fingerprint, and naive fingerprint matching would report every touched cycle as new. The first
implementation was reviewed twice and each review found semantic holes.

## Decision
- **Cycles match by fingerprint, else by shared modules.** SCCs are maximal, so a current cycle that
  shares a module with a baselined one *is* that cycle, changed.
  - Accepted while it does not grow (lost modules, or a rename: same size, different member).
  - Worsened when it grows, or when it overlaps **more than one** baselined entry — two accepted
    cycles fused by a new edge gain no "new" module against their union, so a union test passes
    them silently (the first implementation's bug).
  - Cycle kinds are ranked runtime > deferred > type-only: an entry of the same or stronger kind
    covers the finding, so an `import type` fix (runtime → type-only) stays accepted and does not
    fail CI; strengthening (type-only → runtime) is new.
  - A baselined cycle whose members all sit inside a *reported* finding is "absorbed", not fixed.
- **Metric findings worsen only by the module's own contribution**: fan-out (`coupling`, including
  god modules), re-exports (`barrel-fan-out`), complexity (`hotspots`). Using the full score
  (which includes fan-in) made adding any test that imports a baselined hotspot fail CI.
- Identical findings (same fingerprint) carry a `count`; extra copies are new.

## Consequences
- A module swapped for a different one in a same-size cycle is accepted — accepted trade-off to keep
  renames from failing CI.
- Any new rule with `members` gets overlap matching only within its own rule id unless it is added
  to the cycle ranking in `baseline.rs`.

## Related
- [[2026-11-29-decision-structural-thresholds-and-test-fan-in]] — what the metric findings measure
