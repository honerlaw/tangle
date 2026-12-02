# Read a lint rule's exact count by appending a sentinel violation

**Date**: 2026-12-01
**Type**: pattern
**Theme**: shape-rules
**Summary**: A rule that reports only over its limit shows counts 0 and 1 once a sentinel export is appended
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
`one-export` had to match `agentic/one-export-per-file` exactly. That rule reports only when a file holds more than one exported function, so its output cannot tell 0 exports from 1. A port that counts `export default ident` as 1 would agree on every flagged file and still be wrong.

## Finding
- Append `export function zzSentinel() {}` to each case and run the real rule. It now reports every case with count + 1, which recovers 0 and 1 exactly.
- 29 cases, committed with the measured counts in `crates/tangle-shape/tests/fixtures/one-export-ts/eslint-counts.txt`, found one gap on the first pass: ESLint also counts exports inside a `namespace` body.
- Over seekless's real tree (10,706 files in the rule's scope, no allowlist), ESLint and tangle flagged the same 20 files with identical counts: ESLint took 10.2 s, tangle 1.7 s. The Python predicate matched `test_one_export.py`'s regex on all 1,697 pipeline files that have a public def.
- `file-length` was compared the same way, running ESLint `max-lines` with `max: 0` so every file reports its count. It agreed on 10,858 files.

## Implications
- When a guard reports only above a threshold, lower the threshold or add a sentinel before comparing. Agreement on flagged files alone is not parity.
- Commit the cases with the original tool's measured numbers, so the parity test needs no Node or ESLint at test time.

## Related
- [[2026-11-30-pattern-port-an-import-contract-by-diffing-broken-sets-against-the-original]] — the same proof for import contracts
