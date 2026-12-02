# Permanent exemptions cite a record and must exempt something

**Date**: 2026-12-01
**Type**: decision
**Theme**: exemptions
**Summary**: tangle: allow needs permanent:, 3+ words and an existing record; uncited and unused exemptions are findings
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Every family of rules needs one way to accept a finding for good. Seekless's allowlists carried reasons in comments that nothing checked, and their entries went stale unnoticed (see the exact-ratchet decision).

## Finding
- There are two forms:
  - inline `tangle: allow <rule>[, <rule>] permanent: <reason>`, covering its own line and the next;
  - `tangle: allow-file <rule> …`, for file-level rules such as `one-export`, whose finding points at the extra export rather than at line 1. The first CLI test exposed this: a header comment could not reach the finding.
- `[[exemptions]] {rule, path, reason}` in `tangle.toml` covers every finding of `rule` in the files `path` matches.
- A reason needs `permanent:`, at least three words that are not a placeholder, and at least one existing path under `records` (default `.minerva/`). An exemption that falls short is `suppression-uncited` and exempts nothing. One that exempts nothing is `suppression-unused`, judged only when its rules ran.
- A directive counts only directly after a comment opener and outside a string or code span, judged by an odd count of unescaped quotes or backticks before it. In Markdown, only `<!--` opens one. Without these limits, tangle's own README and exempt.rs tests read as uncited directives.
- The `suppression-*` and `baseline` findings run under every `--only`. An early version dropped them under `--only shape`, so an uncited directive passed.

## Implications
- Tool-native directives (`noqa`, `eslint-disable`, `shellcheck disable=`, …) join this model when phases 3 and 4 run those tools.
- Prefer `[[exemptions]]` for whole files. Use inline forms where the reason belongs beside the code.

## Related
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — the other half: findings waiting to be fixed
