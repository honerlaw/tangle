# Ruff is adopted a rule group at a time through a cited `only`

**Date**: 2026-12-31
**Type**: decision
**Theme**: external-tools
**Summary**: `[external.ruff] only` narrows which Ruff rules run, needs a cited reason, and is the one such key
**Context**: .minerva/work/2026-12-30-ruff-rule-selection (see git history if the worktree has been cleaned up)

## Context
Ruff went from off to nearly every stable rule in one step. On a 3,400-module repository that was
353,195 findings: a 33 MB baseline, or 305 `[[exemptions]]` entries that all said "not yet" (issue
#24). The decision that `[external.<tool>]` holds only facts about the repository left no other way in.

## Finding
`only = ["F", "B", "ASYNC"]` names the groups, prefixes or codes to run.

- **It is cited.** Without a `reason` that names a record it is a `suppression-uncited` finding and
  every rule runs, as for `enabled = false`. It amends the facts-only rule for this one key; levels,
  thresholds and ignore lists are still config errors.
- **Entries are today's stable codes**, checked against a list compiled in from the pinned release
  (`catalog/ruff-rules.json`, written by `scripts/pin-tools.py`), so a bad entry is reported before
  Ruff is fetched. An old name is an error that says the new one, because findings, exemptions and
  baseline entries carry the new one.
- **A rule left out is a rule at `severity = "off"`.** Its baseline entries are stale and its
  exemptions unused. Nothing special was added for either.
- **A `noqa` for a rule that is off is left alone**, by tangle and by Ruff. `RUF100` calls a `noqa`
  for a rule that is not enabled unused, and its fix deletes the comment the rule will need later,
  so the written config names the rules left out in `lint.external`.

Rejected: an uncited key (turning rules off always takes a record), globs in `[[exemptions]]` rule
ids (it hides how much is off), and asking the Ruff binary which rules a selector takes (a config
error would need a download).

## Implications
- Ruff matches `lint.external` entries as plain string prefixes: `D` also covers `DTZ001`. Each
  entry is therefore the shortest prefix that no running rule starts with. The list also hides a
  mistyped code in a `noqa` from `RUF102`.
- Syntax errors and `ruff format --check` are not rules a selector takes, so they always run.
- `tangle import` never writes `only`: a config's `select` is not a cited decision.
- A Ruff bump regenerates `ruff-rules.json`. The test that asks the pinned Ruff about every prefix
  needs `TANGLE_FETCH_TESTS=1`.
- ty and Biome have no `only`.
- tangle does not judge `# NOQA` in capitals or `# ruff: ignore[...]`, though Ruff honours both,
  with or without `only`.

## Related
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — amended: `only` is the one `[external.<tool>]` option besides `enabled` that is not a fact about the repository
- [[2026-12-25-decision-every-rule-runs-at-a-strict-default]] — the cited-reason rule `only` follows
- [[2026-12-26-decision-import-sorts-settings-and-never-loosens]] — why import does not write `only`
- [[2026-12-26-pattern-check-a-reimplementation-against-the-tool-itself]] — how the selector matching was checked
