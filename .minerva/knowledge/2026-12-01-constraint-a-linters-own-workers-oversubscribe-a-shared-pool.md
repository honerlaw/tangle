# A linter's own workers oversubscribe a shared job pool

**Date**: 2026-12-01
**Type**: constraint
**Theme**: external-tools
**Summary**: Run native linters single-threaded inside tangle's pool and with their own result cache; time them against today's cached runs
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Phase 3's first run of seekless's native linters through tangle took 142 s, against 82 s for the same tools run one after another.

## Finding
- **Oversubscription.** tangle runs every linter job in one pool, one job per core. ESLint's `--concurrency=auto` then started its own worker per core inside two of those jobs, so 8 cores carried well over 8 busy threads.
  - Alone, root ESLint took 52 s with workers and 58 s without.
  - Beside the other jobs it took 130 s with workers.
- **Hidden cache.** Today's 82 s was not a cold number. `expo lint` passes ESLint `--cache`, under `.expo/cache/eslint/`.
  - Cached, it took 3.4 s; with `--no-cache` it took 61 s.
  - Without the cache, `npm run check` takes about 140 s cold.
- **The fix.** ESLint runs without `--concurrency`, and with `--cache --cache-strategy content` under `node_modules/.cache/tangle/`.
  - The cache keys on file content and the resolved config, so a cached result is never stale.
  - tangle cold: 82 s. tangle warm: 28 s.

## Implications
- A tool that parallelizes internally gets one core's worth of work in the pool, or the pool's width must shrink by its share. Never both run wide.
- Before calling tangle "slower than today", find every cache today's scripts use. Compare cold with cold and warm with warm.
- ESLint walks git-ignored directories (nested worktrees) unless told otherwise. tangle passes an `--ignore-pattern` per directory git ignores.

## Related
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — the baseline that holds the 318 uncited directives this run found on seekless
