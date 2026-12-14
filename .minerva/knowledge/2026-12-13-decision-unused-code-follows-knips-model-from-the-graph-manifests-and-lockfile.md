# Unused code follows knip's model, read from the graph, manifests and the committed lockfile

**Date**: 2026-12-13
**Type**: decision
**Theme**: unused-code
**Summary**: the `unused` rules (files, exports, npm dependencies, undeclared dependencies) match knip 6.56.0's verdicts for the kinds they cover, using only tangle's import graph, `package.json` files, package-directory JSON configs and the committed lockfile (for peer dependencies) — never `node_modules` and never a tool-specific plugin
**Context**: .minerva/work/2026-12-13-complexity-unused-squawk (phase 2, replan 2026-12-13 "peer dependencies come from the committed lockfile"; see git history if the worktree has been cleaned up)

## Context
tryanllm's strict-static-analysis unit needed knip's job (unused files, exports, dependencies,
unlisted dependencies) inside the one tangle gate. knip resolves through `node_modules` and a
plugin per tool; tangle already has a resolved import graph and promises the same answer whether
a project is installed or not. The owner chose "manifest only"; a divergence gate widened that to
the committed lockfile, because 23 false `unused-dependency` findings on lorestrom and tryanllm
were peer dependencies of used packages, a fact only the lockfile records.

## Decision
- **Reach.** A file is used when an entry reaches it over imports of any kind. Entries: tests,
  `package.json` targets and files its `scripts` name, `.d.ts` files, Python `__main__.py`,
  `conftest.py`, `__main__`-guarded modules and `pyproject` script/entry-point targets, every Rust
  `mod`-tree module, plus configured `entries` globs. A seen-through barrel is reached; a Python
  `__init__.py` is reached with its package; a React Native platform variant with its base.
- **Exports** (TypeScript/JavaScript) are marked reached in `analyze` while following re-exports
  (`ExportBinding.reached`, `Module.reexports`, all `#[serde(skip)]` so graph JSON is unchanged).
  Probed against knip: an entry's re-exports are public; a use inside the defining file does not
  count; a used function/class/variable uses the exported types its signature names (not through
  type aliases or interfaces, one level).
- **Dependencies** are used when a reached module imports them, a `scripts` command runs them
  (name, last segment, or a known command such as `tsc`), a package-directory JSON config or a
  non-dependency `package.json` field names them, an `@types/x` matches an import or tsconfig
  `types`, or a used dependency peers them per the nearest committed lockfile (npm resolved like
  Node, pnpm by importer version; optional peers count; peers of peers follow). `.tsx`/`.jsx`
  credit the JSX runtime. A workspace's use of a root-only declaration counts for the root.

## Implications
- Tool use that lives outside what the rule reads — a GitHub workflow running a binary, a root
  `.releaserc.json` naming plugins, Expo's `app.json` plugins — is reported; the fix is an
  exemption citing a record (tangle's own `tools/release/package.json` is one), not a plugin
  system. This is the deliberate non-goal versus knip.
- Without a lockfile, or with yarn's, peers are unknown and a peer-only dependency is reported.
  Under pnpm, a peer the package does not declare is not followed further.
- Parity: on tryanllm, tangle's findings equal knip's in-scope findings; on lorestrom, the five
  extra findings are each a `ignoreDependencies` knip needed, Expo plugin knowledge, or a true
  positive. Graph JSON and every existing rule's findings stayed byte-identical (32 snapshot files).

## Related
- [[2026-12-13-decision-tangle-owns-per-function-cognitive-complexity]] — the same unit's case for tangle absorbing an outside linter's job
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — the release tooling tangle's own config exempts
