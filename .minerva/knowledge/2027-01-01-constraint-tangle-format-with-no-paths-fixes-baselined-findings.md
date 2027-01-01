# `tangle format` with no paths also fixes findings the baseline accepts

**Date**: 2027-01-01
**Type**: constraint
**Theme**: external-tools
**Summary**: Bare `tangle format` fixes baselined findings, making the baseline stale; pass the changed paths
**Context**: .minerva/work/2026-12-31-react-native-a11y-rules (see git history if the worktree has been cleaned up)

## Context
tangle's own repository holds `ruff/format`, `ruff/E501` and `biome/format` findings in `tangle-baseline.json` for scripts and release stubs. During this unit, a bare `tangle format` was run to fix one Rust file's formatting.

## Finding
With no `PATHS`, `tangle format` formats check's whole file set with Biome, `ruff format` and rustfmt. It rewrote eight Python and JavaScript files the baseline holds. `tangle check .` then failed with 57 findings, 54 of them `baseline stale`, and `tangle_checks_itself_clean` failed with them. Reverting those files restored the clean check.

## Implications
For a change to Rust code only, run `cargo fmt -p <crate>`, or `tangle format <changed paths>`. After any bare `tangle format`, check `git status` for files outside the change.

## Related
- [[2026-12-14-decision-tangle-format-writes-exactly-what-check-judges]] — why bare `tangle format` covers the whole file set
