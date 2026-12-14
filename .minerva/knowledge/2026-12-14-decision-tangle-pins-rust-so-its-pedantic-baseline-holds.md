# tangle pins Rust, so its pedantic baseline matches CI and releases

**Date**: 2026-12-14
**Type**: decision
**Theme**: releases
**Summary**: clippy's pedantic lints change between releases, so tangle pins `rust-toolchain.toml` (1.100.1, clippy and rustfmt) and CI and release run `rustup toolchain install` from it; a Rust upgrade is its own change that re-baselines
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 2; see git history if the worktree has been cleaned up)

## Context
Phase 2 runs clippy's `pedantic` group on tangle itself, with its findings held in
`tangle-baseline.json`. CI installed whatever Rust was stable that day (1.100.1 when this was
written), while a developer machine had 1.93, which reports a different set of pedantic findings.

## Decision
- `rust-toolchain.toml` pins `channel = "1.100.1"`, `profile = "minimal"` and
  `components = ["clippy", "rustfmt"]`.
- `ci.yml` and `release.yml` run a bare `rustup toolchain install`, which reads the file. They no
  longer run `rustup default stable`. rustup 1.28 stopped installing an override toolchain on first
  use, so the install has to be explicit. The release job's `rustup target add` applies to the
  pinned toolchain, because it runs after checkout.
- Rejected:
  - fixing every pedantic finding, because a floating stable can still add lints that fail CI on
    any day;
  - baselining under the local toolchain, because CI's clippy differs.

## Consequences
- Upgrading Rust is a pull request that bumps the pin and re-baselines, rather than a CI failure
  on some morning.
- `install::cargo` already checks the running `rustc` against the pin. A checkout without the
  toolchain gets a run error naming `rustup toolchain install`.

## Related
- [[2026-12-14-bug-denied-clippy-lints-leave-dependent-crates-unchecked]] — found while taking this baseline
