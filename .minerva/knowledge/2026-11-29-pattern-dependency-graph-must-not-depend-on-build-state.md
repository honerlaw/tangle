# A TypeScript dependency graph must not depend on whether the repo was built

**Date**: 2026-11-29
**Type**: pattern
**Theme**: typescript-resolution
**Summary**: Workspace imports resolving into ignored build output must map back to source, or edges vanish
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
Monorepo packages usually point `exports`/`main`/`types` at compiled output (`dist/index.js`,
`dist/types/index.d.ts`) that is gitignored. A resolver that follows the manifest literally
lands on a file that is not a project module — or on nothing at all in a fresh CI checkout.

## Finding
On seekless, `@seekless/contract` (`exports` → `./dist/index.*`, compiled from `gen/js` by its
own tsconfig) resolved into the ignored `dist/` and was **silently dropped**: 3,072 imports
with no edge and no diagnostic, invisible in the first real-repo triage because nothing was
reported. The same project built vs unbuilt gave different graphs.

The fix maps output back to source, in order: the package tsconfig's `outDir` → `rootDir`;
then a generic `dist|build|lib|out|esm|cjs[/types|/esm|…]` → `src/` (or the package root)
rewrite; plus reading `exports` (conditions and `*` subpatterns) and `main`/`module`/`types`
directly when `node_modules` is absent. The generic rewrite only applies to a directory that
contains no project files — otherwise a real `src/lib/` would turn a broken `./lib/x` import
into a false edge to `./x`.

## Implications
- A run that reports *nothing* for an import is the dangerous failure: prefer surfacing an
  unresolved diagnostic over `Ignore` whenever a bare workspace specifier cannot be mapped.
- When validating on a real repo, compare edge counts into each workspace package, not just
  findings — a dropped edge set produces no false positives to triage.
- Assets reached through an alias (`@/logo.png`) resolve inside the project but are not
  modules: ignore them, never classify them as external packages.

## Related
- [[2026-11-29-reference-oxc-resolver-usage]] — the resolver settings this builds on
