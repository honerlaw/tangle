# The docs site is a second copy of the README, and both change with the code

**Date**: 2026-12-23
**Type**: decision
**Theme**: documentation
**Summary**: mdBook site in docs/src repeats the README; every behaviour change updates both via docs-sync
**Context**: .minerva/work/2026-12-23-docs-site (see git history if the worktree has been cleaned up)

## Context
The user asked for a GitHub Pages site covering everything tangle looks for and how a run
executes, then for a skill that keeps it in step with code changes. tangle's own error messages
cite README sections by name, and `scripts/set-version.py` rewrites version pins in the README,
so moving the text out of the README would have broken both.

## Finding
- `docs/` is an mdBook, built and deployed by `.github/workflows/docs.yml` from a pinned,
  checksum-verified mdBook release. The README stays whole.
- The `docs-sync` skill (`.claude/skills/docs-sync/SKILL.md`) maps source files to pages.
  `CLAUDE.md` says to run it after every code change. That is an instruction, not enforcement.
- Four `docs-*` checks in `tangle.toml` are what CI enforces: every rule id, tool name and
  declarative check kind is mentioned, and `SUMMARY.md` lists every page.
- Pages write `<version>` for a release number: `set-version.py` does not touch `docs/`.

## Implications
- The guard checks prove a name is mentioned, never that the text about it is right.
- Nothing in CI checks links or anchors in the built site: renaming a heading breaks them silently.
- Where the README and the code disagree, the site follows the code. On 2026-12-23 the README
  still said the unused-code answer is the same with or without `node_modules`, listed a `.ts`
  file with Biome switched off as an `external-coverage` finding, and said `tangle tools list`
  shows binary paths. None of the three holds.

## Related
- [[2026-12-23-pattern-universal-claims-in-docs-fail-against-the-binary]] — how to write the pages
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — why docs commits cut no release
