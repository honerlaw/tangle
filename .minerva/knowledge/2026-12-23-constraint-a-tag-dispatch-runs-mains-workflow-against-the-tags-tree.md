# A tag dispatch runs main's workflow file against the tag's tree

**Date**: 2026-12-23
**Type**: constraint
**Theme**: releases
**Summary**: Dispatching `release.yml` with a `tag` takes inline steps from `main` and scripts from the tag
**Context**: .minerva/work/2026-12-23-mit-license (see git history if the worktree has been cleaned up)

## Context
`release.yml` can be dispatched with a `tag` to finish a release whose jobs failed after the
re-run window, or to publish a hand-made pre-release tag. The MIT license unit added `LICENSE`
to each tarball in the workflow's inline Package step, and a reviewer noticed what that does to
a dispatch of an older tag.

## Finding
A `workflow_dispatch` runs the workflow file of the ref it is dispatched from, normally `main`,
while the build and publish jobs check out `ref: <tag>`. So:
- the **inline `run:` steps** are `main`'s, whatever the tag;
- the **scripts** those steps call (`scripts/package.py`, `scripts/release-assets.sh`) are the
  tag's own.

An inline step that assumes something only newer trees have fails on every older tag. Written
unconditionally, `tar … tangle LICENSE` would have failed in `tar` for every tag up to v3.1.0,
breaking the documented recovery path.

## Implications
- An inline step in `release.yml` must work on every tag it can be dispatched against: test for
  what newer trees added (`[[ -f LICENSE ]]`), or put the logic in a script, which travels with
  the tag.
- A guard like that fails open on new trees too. Pair it with a check that fails the pull request
  when the thing it tests for goes missing (here, the `license-is-at-the-root` check).
- A script may require what its own tree has: `package.py` exits when `LICENSE` is missing, and
  an older tag never runs that version.
- Logic moved from an inline step into a new script subcommand breaks dispatches of tags whose
  script lacks the subcommand.

## Related
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — the release flow and its tag dispatch
- [[2026-12-23-decision-tangle-is-mit-licensed-and-every-package-carries-the-text]] — the change that met this constraint
