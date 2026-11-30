# Directional finding identities must be one fingerprint part, because fingerprint() sorts its parts

**Date**: 2026-11-30
**Type**: pattern
**Theme**: baselines
**Summary**: `fingerprint()` sorts parts; encode ordered identities like `a->b` as one string
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
`tangle_core::fingerprint(rule_id, parts)` sorts `parts` before hashing, so a cycle's fingerprint does not depend on member order. The first draft of the indirect-ban and `independence` fingerprints passed `["chain", from, to]` as three parts.

## Finding
Sorting made `box → coordinator` and `coordinator → box` hash the same. A baseline accepting one direction would have hidden the other. The fix was to encode the identity as one part: `chain:{from}->{to}`. A test now asserts that the two directions of an independence violation fingerprint differently.

## Implications
- Any finding whose identity has a direction (importer→imported, source→target, pair order) must put the ordered tuple into one string part.
- Use separate parts only for genuinely unordered members, such as cycle members.

## Related
- [[2026-11-29-decision-baseline-matching-for-cycles-and-metrics]] — the baseline matching that consumes these fingerprints
