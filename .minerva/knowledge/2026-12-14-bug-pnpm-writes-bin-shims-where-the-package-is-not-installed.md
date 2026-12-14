# pnpm writes `.bin` shims in a package that does not install the tool

**Date**: 2026-12-14
**Type**: bug
**Theme**: external-tools
**Summary**: in a pnpm workspace a package's `node_modules/.bin/tsc` exists while `typescript` is installed only at the root, so a lookup that stops at the first shim cannot read the version; tangle uses the nearest node_modules that holds both the shim and the package
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 2; see git history if the worktree has been cleaned up)

## Context
Phase 2 adoption enabled tsc for lorestrom (pnpm 10, `typescript ~6.0.3` declared only in the root
`package.json`). Every project under `apps/` and `packages/` was a run error: "cannot read
apps/server/node_modules/typescript/package.json".

## Finding
- pnpm writes `apps/server/node_modules/.bin/tsc` even though `apps/server` does not depend on
  `typescript`. The package itself is installed only at the root.
- `install::node` took the nearest `node_modules` with the shim, then looked for the package beside
  it to read its version and check it against the lockfile.

## Implications
- The install is the nearest `node_modules` that holds both `.bin/<tool>` and `<package>/package.json`.
  This finds the root install in pnpm workspaces and leaves npm's layout unchanged.
- The fix landed in tangle 2.0. Before it, `[external.tsc]` and `[external.eslint]` were unusable in
  such a pnpm package.

## Related
- [[2026-12-14-reference-strict-linter-adoption-in-tryanllm-seekless-lorestrom]] — the adoption that surfaced it
