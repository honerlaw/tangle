# pnpm 12 writes `pnpm-lock.yaml` as two YAML documents

**Date**: 2026-12-31
**Type**: bug
**Theme**: external-tools
**Summary**: pnpm 12 locks itself in a first YAML document; tangle's two lockfile readers must read every document
**Context**: .minerva/work/2026-12-31-pnpm-two-document-lockfile (see git history if the worktree has been cleaned up)

## Context
With pnpm 12.31.0 and a `packageManager` field in `package.json`, tsc ended the run with
"pnpm-lock.yaml does not lock typescript" although it was locked (#27).

## Finding
- The first document locks pnpm itself (`packageManagerDependencies`) and the second is the
  project's lockfile. Both have a `.` importer.
- Two separate readers took `docs.first()`: `pnpm_locked` in `crates/tangle-external/src/install.rs`,
  which failed loudly for tsc and ESLint and silently for `npm_lock_version`, and `Lock::pnpm` in
  `crates/tangle-rules/src/unused.rs`, which lost every peer dependency, so a dependency used only
  as a peer was reported as unused.
- Both now read every document and merge entries by importer.

## Implications
- `tangle_select::doc::parse` returns every document of a YAML stream. Taking the first is only right
  for a file known to hold one.
- A change in how pnpm writes its lockfile has to be made in both readers.

## Related
- [[2026-12-14-bug-pnpm-writes-bin-shims-where-the-package-is-not-installed]] — the other pnpm layout the install lookup allows for
- [[2026-12-13-decision-unused-code-follows-knips-model-from-the-graph-manifests-and-lockfile]] — why the unused rules read peers from the lockfile
