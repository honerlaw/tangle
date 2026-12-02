# A Python code pattern cannot put arguments after a keyword argument

**Date**: 2026-12-01
**Type**: constraint
**Theme**: declarative-checks
**Summary**: `f($$$A, kw=$V, $$$B)` never matches in Python; match `f($$$ARGS)` and constrain ARGS with `where`
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Porting seekless's `test_log_calls_do_not_pass_host` and `test_crawl_clients_take_the_tiered_proxy` to `pattern` checks (ast-grep-core 0.51.3 over tangle's tree-sitter grammars).

## Finding
- In Python, `$R.$M($$$A, host=$V, $$$B)` matched nothing, even `logger.info('a', host=h)`. `$R.$M($$$A, host=$V)` matched, but only a call whose last argument is `host=`.
- The pattern is itself parsed as Python. A positional `$$$B` after a keyword argument is not valid Python, so the pattern cannot express "a keyword argument anywhere".
- tangle's `where = { VAR = "<regex>" }` constraint fixes this. It tests a metavariable's text, joining a `$$$` metavariable's nodes with `, `. The working form is `$F($$$ARGS)` with `ARGS = '(?:^|,\s*)host\s*='`.

## Implications
- Write a Python "passes keyword X" rule as a call pattern plus a `where` on its arguments. A seekless port that needs more than one keyword combines them in that regex.
- Check every new Python pattern against a positive case before trusting a clean result. A pattern that cannot match passes silently, and selector floors only apply to `require`.

## Related
- [[2026-12-01-pattern-read-a-lint-rules-exact-count-with-a-sentinel]] — the same rule: prove a check can fail before trusting its pass
