# tsgolint gets the flags tangle forces on tsc through its source_overrides

**Date**: 2026-12-31
**Type**: decision
**Theme**: external-tools
**Summary**: A shell script between oxlint and tsgolint replaces the request's empty source_overrides with each tsconfig under tsc's forced strict flags
**Context**: .minerva/work/2026-12-31-own-oxlint-type-aware (see git history if the worktree has been cleaned up)

## Context
tangle passes tsc strict flags on its command line, where tsgolint cannot see them. Judging the weaker
program, tsgolint calls `String(parts[0])` unnecessary, and tsc then rejects the code without it: no
spelling passes both. The user chose this fix over documenting the gap.

## Finding
- **How.** oxlint runs the program at `OXLINT_TSGOLINT_PATH` and writes a JSON request with
  `"source_overrides":null` to it. tangle's script puts a path-to-content map there and runs the real
  tsgolint. Nothing in the repository is written.
- **Replace the null, do not add a key.** tsgolint refuses a duplicate key. If a later oxlint sends a map
  of its own, every run ends with that error, so the change cannot pass unnoticed.
- **`noEmit` is set, except on composite projects.** Without it an `outDir` with no `rootDir` is a
  config error; with it, a project that references the composite one is refused. Overrides are
  inherited through `extends`, so a composite project, linted or only referenced, gets `noEmit: false`
  written out.
- **Two names per tsconfig.** tsgolint resolves the directory it runs in, and not a `tsconfig.json` that
  is itself a symlink. The map holds both paths.
- **The script lives in tangle's cache,** not the scratch directory: a temporary directory may be mounted
  `noexec`.

## Implications
- A flag added to `TSC_STRICT` reaches oxlint with no other change.
- An editor has no such script: it judges under the tsconfig as written. The docs say so.

## Related
- [[2026-12-31-decision-tangle-owns-oxlint-for-type-aware-rules-only]] — the tool this serves
