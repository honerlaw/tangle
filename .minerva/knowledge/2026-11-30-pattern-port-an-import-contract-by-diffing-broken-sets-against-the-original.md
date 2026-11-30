# Prove a contract port by comparing broken-contract sets with the original tool on a mutation matrix

**Date**: 2026-11-30
**Type**: pattern
**Theme**: import-bans
**Summary**: Run original tool and tangle on one mutated clone; broken-contract sets must match per mutation
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
The proposal requires every ported guard to be proved from both sides: the mutations the old guard caught are still caught, and the clean repo stays clean. Checking only that tangle flags the planted line misses extra or missing findings elsewhere. One planted import usually breaks several contracts through indirect chains.

## Finding
The proof that held up has three steps:
1. Make a shallow scratch clone of the consumer repo.
2. For each mutation (append one import), run both the original tool (`lint-imports`, with `PYTHONPATH` pointing at the clone's `src`) and tangle.
3. Map each tangle finding to its contract and compare the two sets of broken contracts. Then revert with `git checkout -- .`.

Phase 1 ran 10 cases this way: the clean tree, 8 mutations and the ignored-edge case. The sets matched in all 10. One mutation (box imports a coordinator module) broke contracts 1, 4 and 6 in both tools, which a "planted line flagged?" check would not have shown. The scripts were `compare-lint-imports.py` and `mutate-seekless.sh`, kept in the work unit's session scratchpad.

## Implications
- Phases 2–4 port jscpd, the convention tests and infra_lint. Each needs the same comparison against the original tool's verdicts on one mutated clone, not just tangle-only assertions.
- Run tangle on the real checkout, read-only with `--config` and `--no-baseline`, for the clean result. Do every mutation in a disposable clone.
- tangle reports one finding per (from entry, target entry), while import-linter reports one per contract. Compare at contract level, not by finding count.

## Related
- [[2026-11-29-constraint-qlty-diff-mode-hides-cross-file-findings]] — why the comparison runs whole-repo
