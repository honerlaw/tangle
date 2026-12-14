# Denied clippy lints leave the crates that depend on a failing one unchecked

**Date**: 2026-12-14
**Type**: bug
**Theme**: external-tools
**Summary**: under `-D warnings` a crate whose lints fail never produces its metadata, so cargo never checks its dependents and their findings silently vanish; tangle runs clippy's groups as warnings with `--keep-going` and counts every warning
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 2; see git history if the worktree has been cleaned up)

## Context
tangle has run `cargo clippy --all-targets -- -D warnings` since its first clippy adapter. Phase 2
added `-W clippy::pedantic`, and tangle's own workspace began reporting pedantic findings.

## Finding
- With `-D warnings`, a lint finding is a compile error. The crate stops before producing its
  `.rmeta`, so cargo cannot check any crate that depends on it, and reports nothing for them.
- On tangle itself the run reported 79 findings, all from the lowest crates. Run as warnings, the
  same toolchain reported 400, spread over all ten crates.
- The hole was there from the start, but no clippy finding existed in tangle to expose it. A
  consumer with one clippy error in a base crate had every dependent crate unchecked.

## Implications
- clippy runs `-W clippy::all -W clippy::pedantic` with `--keep-going` and no `-D warnings`.
  `parse_clippy` already turns every warning into a finding, so nothing becomes less strict.
- For any tool that stops at its first failing unit, a finding count is evidence only about the
  units it reached. Run it so that a finding does not stop the run, and count findings instead.

## Related
- [[2026-12-03-bug-checkov-skips-an-unreadable-workflow-silently]] — the same lesson for another tool: an aggregate result is not evidence that every input was checked
