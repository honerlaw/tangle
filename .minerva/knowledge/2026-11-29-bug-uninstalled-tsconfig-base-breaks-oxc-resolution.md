# A tsconfig `extends` of an uninstalled package breaks every oxc resolution under it

**Date**: 2026-11-29
**Type**: bug
**Theme**: typescript-resolution
**Summary**: oxc_resolver fails every import under a tsconfig whose extends is not installed; tangle falls back to its own paths/baseUrl
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Symptom
On a `git archive` copy of the calibration repo (no `node_modules`), 21,423 imports were unresolved
and ~5k edges were missing, while the installed tree resolved everything. CI typically checks out
without installing, so tangle under Qlty would have produced this graph.

## Root cause
The repo's root and frontend tsconfigs use `"extends": "expo/tsconfig.base"`. With
`TsconfigDiscovery::Auto`, `oxc_resolver` loads the file's tsconfig before resolving; when the
`extends` package is missing it returns `ResolveError::TsconfigNotFound` for **every** specifier,
including plain relative imports.

## Fix
`resolve_from` retries tsconfig-class errors (`TsconfigNotFound`, `TsconfigCircularExtend`,
`TsconfigSelfReference`, `Json`, and `PackagePathNotExported` for an installed package that does
not export the base) with a second resolver that has tsconfig discovery off, first applying the
tsconfig's own `paths` / `baseUrl` as parsed by tangle (`tsconfig.rs`: exact pattern, else longest
`*` prefix; inherited `paths` resolve against the effective `baseUrl` after the extends chain
merges, else the declaring config's directory). The uninstalled copy's graph is now identical to
the installed tree. Regression fixture: `crates/tangle-lang-typescript/tests/fixtures/ts-uninstalled`.

## Lesson
Validate on a checkout *without* dependencies installed, not just the developer's working tree, and
diff the edge sets: missing edges produce no findings to triage.

## Related
- [[2026-11-29-reference-oxc-resolver-usage]] — resolver settings this builds on
- [[2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state]] — the same failure class for build output
