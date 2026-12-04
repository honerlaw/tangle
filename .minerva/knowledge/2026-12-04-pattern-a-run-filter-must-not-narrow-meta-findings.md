# A run filter must not narrow the meta findings that judge the whole run

**Date**: 2026-12-04
**Type**: pattern
**Theme**: exemptions
**Summary**: `--only` narrows which rules run, never the suppression, baseline or coverage findings about them
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (phases 2 and 4; see git history if the worktree has been cleaned up)

## Context
`tangle check --only <family|rule>` runs part of the catalog. Some findings are not about files
but about the run itself: `suppression-uncited`, `suppression-unused`, `baseline`, and
`external-coverage`.

## Finding
The same bug appeared twice:
- **Phase 2.** `suppression-*` and `baseline` dropped out under `--only shape`, and an uncited
  inline directive passed. They now run under every `--only`. To avoid the
  reverse error, `suppression-unused` is reported only when every rule the exemption names ran.
- **Phase 4.** `external-coverage` counted only the tools `--only` selected. A run of one tool then
  reported every file the other tools lint as uncovered. Coverage now counts every configured tool
  (`External.configured`), whichever ones this run executes.

## Implications
- A meta finding asks a question about the whole configuration. Compute it from the configuration,
  not from the run's selection.
- When it can only be judged from what ran (an exemption is unused only if its rule ran), skip it
  instead of guessing.
- A new run filter (paths, a changed-files mode) faces the same choice for every meta finding.

## Related
- [[2026-12-01-decision-permanent-exemptions-cite-a-record-and-must-exempt-something]] — the suppression findings this protects
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — the baseline findings this protects
