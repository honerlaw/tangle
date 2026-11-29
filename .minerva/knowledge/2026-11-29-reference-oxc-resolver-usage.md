# Using oxc_resolver 11 for a whole-repo TypeScript graph

**Date**: 2026-11-29
**Type**: reference
**Theme**: typescript-resolution
**Summary**: oxc_resolver settings and quirks for per-file tsconfig, workspaces without node_modules, runtime-first files
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
`tangle-lang-typescript` resolves every import of a monorepo with `oxc_resolver` 11.23. Several
behaviours are only visible in its source (`src/lib.rs`, `src/options.rs`).

## Finding
- **Per-file tsconfig**: `tsconfig: Some(TsconfigDiscovery::Auto)` only works with
  `resolve_file(file, spec)`; `resolve(dir, spec)` ignores Auto (documented in a doc comment).
- **Workspaces without node_modules**: resolving the specifier *from inside the package*
  (`resolve_file(<pkg>/package.json, "@scope/pkg/sub")`) triggers package self-reference, which
  applies that package's `exports` map. Fall back to reading `exports`/`main` yourself when the
  targets are unbuilt output.
- **Runtime-first**: put `.d.ts` after `.js` in `extensions` and in the `.js` `extension_alias`
  list, and leave `types` out of `condition_names`/`main_fields`; otherwise `./a.js` with a sibling
  `a.d.ts` resolves to the declaration and the real runtime cycle through `a.js` disappears.
- **Node built-ins**: `builtin_modules: true` makes `fs`/`node:fs` an `Err(ResolveError::Builtin)`.
- `symlinks` defaults to true, so pnpm `node_modules/@scope/pkg` links resolve to the real path
  inside the workspace (strip the canonical project root to get a module path).
- Import elision is a compiler option, not resolution: read `verbatimModuleSyntax`,
  `preserveValueImports`, `importsNotUsedAsValues`, `emitDecoratorMetadata` (and `outDir`/`rootDir`)
  from the nearest tsconfig yourself, following relative `extends` (string or array). tsconfig is
  JSONC: strip comments and trailing commas before `serde_json`.

## Implications
- Any change to `ResolveOptions` must be re-checked against a JS-with-sibling-`.d.ts` case and an
  unbuilt workspace package (both are in `tests/fixtures/ts-edge-cases`).

## Related
- [[2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state]] — why the fallbacks exist
