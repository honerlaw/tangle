# Proposal: pnpm-two-document-lockfile

**Date**: 2026-12-31
**Status**: Shipped (2026-12-31)
**Closes**: #27

## Goal
tangle reads the project's dependencies from a `pnpm-lock.yaml` that holds two YAML documents, as pnpm 12 writes it when `package.json` has a `packageManager` field.

## Why
The first document locks pnpm itself and the second is the project's lockfile. tangle read only the first, so:
- `tsc` and ESLint end the run with "pnpm-lock.yaml does not lock typescript" although it is locked (#27);
- `npm_lock_version` silently finds no locked Biome version, so `tangle sync` does not report a mismatch;
- the `unused-dependency` rule has its own reader (`Lock::pnpm` in `crates/tangle-rules/src/unused.rs`) with the same defect, which the issue does not mention: peers are unknown, so a dependency used only as a peer is reported.

## Approach
Both readers look at every document instead of `docs.first()`.
1. `pnpm_locked` (`crates/tangle-external/src/install.rs`): the first document whose importer entry lists the package gives the version.
2. `Lock::pnpm` (`crates/tangle-rules/src/unused.rs`): importers and packages are merged over the documents. Both documents have a `.` importer, so entries are merged by importer, not replaced.

Rejected: reading only the last document. It works for what pnpm writes today but relies on the order, and is no simpler. The two readers stay separate: they want different things from the file, and the shared part is one iterator.

No message, flag or documented behaviour changes: the docs already say `pnpm-lock.yaml` is read.

## Success criteria
- A unit test with a two-document lockfile shows `install::node` and `npm_lock_version` returning the project's locked version, and a version mismatch still being an error.
- A unit test with a two-document lockfile shows `Lock::pnpm` giving the peers of a root and of a workspace-package dependency.
- Each new test fails without its fix.
- In a repository installed by pnpm 12.31.0 with a two-document lockfile, `tangle check` runs tsc instead of ending with "does not lock typescript".
- The existing single-document tests pass unchanged, as do `cargo test --workspace --locked` and `tangle check .`.

## Open Questions
None.
