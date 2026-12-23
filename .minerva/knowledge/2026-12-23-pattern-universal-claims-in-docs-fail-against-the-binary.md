# Sentences saying "every", "only" or "never" are the ones the binary disproves

**Date**: 2026-12-23
**Type**: pattern
**Theme**: documentation
**Summary**: Four verification passes disproved universal claims; reproduce each with the binary, or scope it
**Context**: .minerva/work/2026-12-23-docs-site (see git history if the worktree has been cleaned up)

## Context
The "How a run executes" page was verified four times against the source and the binary. Each
pass disproved sentences the previous one had left, and some of the corrections were wrong too.

## Finding
- What failed was generalisation, not detail: "config is validated here", "the linters for the
  languages found are added", "never reads `node_modules`", "these three run repository code".
- Several came from the README, so agreeing with the README was not evidence.
- Rewording a universal claim usually produced another false one. Deleting it, or giving one
  reproduced example, held.

## Implications
- Check a sentence about run behaviour with the binary on a scratch repository before writing it.
- Mark a list of observed behaviour as observed, not exhaustive.
- Do not write a success criterion that requires a universal ("and no other tool"): it can force
  the page to say something false.

## Related
- [[2026-12-23-decision-the-docs-site-is-a-second-copy-of-the-readme]] — the pages this applies to
- [[2026-12-23-constraint-cargo-config-can-replace-clippy-and-rustfmt]] — what one such check uncovered
