# ESLint no-restricted-imports sees only static imports, so a tangle port must allow deferred ones

**Date**: 2026-11-30
**Type**: constraint
**Theme**: import-bans
**Summary**: ESLint import bans skip `import()`; tangle counts deferred imports unless a ban sets `allow-deferred`
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Phase 1 ported seekless's five ESLint `no-restricted-imports` blocks to tangle's `banned-edges`. tangle follows grimp, where every edge kind counts, including deferred imports (`import()` and an import inside a function).

## Finding
On seekless's real tree (60b70948c), the first port gave 19 findings where ESLint gives none:
- 18 test files `await import("react-native")` inside mock factories;
- the posthog provider lazy-loads `posthog-js` with `import()`. That lazy load is the sanctioned route, because a static import crashes the native app.

ESLint's rule only visits import and export declarations, so it never sees any of them. tangle gained a per-ban `allow-deferred` option. With it set on the ESLint ports, the tree is clean, and every planted static import is still caught.

## Implications
- Every ESLint import-ban port sets `allow-deferred = true`. Leave it off and the port is stricter than the original, flagging deliberate lazy loads.
- import-linter ports leave it off, because grimp counts deferred and `TYPE_CHECKING` imports.
- A whole-module import (namespace import, `export *`, `require`, side effect) always counts as taking a banned name, which is stricter than ESLint for `require` and side effects.
- Type-only status is tangle's inference, not only `import type` syntax. An untagged import used only as a type is allowed under `allow-type-only`, which is less strict than ESLint and matches seekless's stated reason for the rule.

## Related
- [[2026-11-30-pattern-port-an-import-contract-by-diffing-broken-sets-against-the-original]] — the verification method that surfaced this
