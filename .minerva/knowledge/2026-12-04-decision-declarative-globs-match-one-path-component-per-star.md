# Declarative globs match one path component per `*`; graph and shape globs do not

**Date**: 2026-12-04
**Type**: decision
**Theme**: declarative-checks
**Summary**: In `[[checks]]` selectors `*` stays inside one directory; graph and shape globs keep `*` crossing `/`
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (phase 3; see git history if the worktree has been cleaned up)

## Context
Phase 3 ported about 41 seekless pytest convention tests to declarative `[[checks]]`. Those tests
use `pathlib` globs, where `packages/*` names the directories directly under `packages/`. tangle's
graph and shape rules already used globset's default, where `*` also crosses `/`.

## Finding
- Declarative selectors compile globs per path component, so `*` never crosses `/`. Under the
  default, `packages/*` also matched `packages/a/src` and every file below it, and a
  "required in each package" check selected the wrong set.
- Graph (`banned-edges`, layers) and shape (`one-export`, `file-length`, `copied-code`) globs keep
  `*` crossing `/`. Their configs were written and verified that way in phases 1 and 2, and
  changing them would silently widen or narrow ported rules.

## Implications
- The same glob text can select different files in a `[[checks]]` entry and a `[rules.*]` entry.
  Write `**` when depth is meant, in both places, and the two agree.
- A port of a pathlib- or shell-glob test goes to a declarative check unchanged. A port of an
  ESLint `files`/`ignores` glob (minimatch, where `*` also stays in one component) needs the same
  care in a shape rule.

## Related
- [[2026-11-30-pattern-port-an-import-contract-by-diffing-broken-sets-against-the-original]] — the two-sided comparison that caught this
