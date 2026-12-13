# squawk runs every rule and requires the migration runner's transaction fact

**Date**: 2026-12-13
**Type**: decision
**Theme**: external-tools
**Summary**: `[external.squawk]` turns on all 26 opt-in rules and has no default for `assume-in-transaction`, because 14 squawk rules read it and only the repository's migration runner knows whether each file runs inside BEGIN/COMMIT
**Context**: .minerva/work/2026-12-13-complexity-unused-squawk (phase 1; see git history if the worktree has been cleaned up)

## Context
squawk 2.75.0 lints Postgres migration SQL. Its `assume_in_transaction` setting changes what 14
rules report (`transaction-nesting`, `ban-concurrent-index-creation-in-transaction`,
`constraint-missing-not-valid`, `prefer-robust-stmts`, `adding-foreign-key-constraint`, …).
squawk defaults it to false, which is wrong for any runner that wraps each file in a transaction.

## Decision
- Every rule on: tangle's config lists the 26 opt-in rules explicitly and excludes none. The
  deprecated alias `require-timeout-settings` is left out; its two default rules are on.
- `assume-in-transaction` is required, with no default: a wrong value hides real findings or
  reports false ones, and it is a fact about the repository, not a strictness knob, so it fits
  [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]].
- `paths` defaults to `**/migrations/**/*.sql`; a glob selecting no `.sql` file is an error.
  `pg-version` is optional.
- squawk's inline directives (`-- squawk-ignore`, `-- squawk-ignore-file`,
  `-- squawk-disable-assume-in-transaction`) are held to the citation rule.

## Implications
- `[external.squawk]` turns on `external-coverage` like any outside tool; SQL files are not a
  coverage category, so a seed or fixture `.sql` outside `paths` is neither linted nor a gap.
- On tryanllm's drizzle-kit migration it reports `require-table-schema`, `prefer-identity`,
  `require-lock-timeout` and `require-statement-timeout`: generated migrations need a schema,
  identity columns and timeout `SET`s to pass.
- squawk prints 0-based lines and columns, and exits 1 both on findings and on an error (then
  with no JSON): tangle adds 1 to positions and treats an empty report at exit 1 as an abort.

## Related
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — the pinning and strictness policy squawk follows
- [[2026-12-04-reference-outside-linter-quirks-tangle-works-around]] — the other tools' quirks of the same kind
