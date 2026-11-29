# Qlty diff mode hides findings whose primary location is an unchanged file

**Date**: 2026-11-29
**Type**: constraint
**Theme**: qlty-integration
**Summary**: Plain `qlty check` keeps only issues located in changed files; cross-file cycles can vanish
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
tangle runs as a Qlty plugin over the whole repository (literal `.` target), but its
findings are cross-file: a cycle spans several modules and is reported at one import site.
The proposal left open how Qlty's default (changed-files-only) mode treats such findings.

## Finding
Verified with qlty 0.674.0 via `scripts/qlty-smoke.sh --diff`: `qlty check --all` reports the
planted cycle, but after touching only `src/lib.rs`, plain `qlty check` reports "No issues".
Qlty filters issues to changed files by their **primary location**, regardless of the
plugin's target type. A cycle introduced by editing a file other than the one the finding
is anchored on is therefore invisible in diff mode.

## Implications
- Gate CI on `qlty check --all`, or on `tangle check` itself; document this wherever the
  plugin is described (README "Diff mode caveat").
- tangle's own baseline (phase 3) is the reliable "new findings only" mechanism; do not rely
  on Qlty's diff filtering for cross-file rules.
- Choosing a different primary location does not fix this in general — any single anchor
  can be an unchanged file.

## Related
- [[2026-11-29-reference-qlty-plugin-mechanics]] — how the plugin is wired into Qlty
