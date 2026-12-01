# Copied code anchors each copy to its first occurrence, within one language family

**Date**: 2026-12-01
**Type**: decision
**Theme**: shape-rules
**Summary**: Sorted reads plus first-occurrence anchoring give one report per tree; TS/JS, Python and Rust never pair
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
`copied-code` replaces seekless's jscpd gate. jscpd's results depend on read order, so seekless wraps it to read sorted git-tracked files. jscpd also scanned about 25 s of seekless.

## Finding
- Tokens are tree-sitter leaves with comments dropped, and each string literal is one token. A window of `min-tokens` is hashed and rolled, and a hit is confirmed against the token hashes.
- Files are read in sorted path order, and each window is recorded at its first occurrence. A block shared by N files gives N−1 pairs, all anchored to the sorted-first copy. All 6 orders of three copies give one report.
- The finding is per unordered file pair, with `quantity` set to the copied tokens. The exact ratchet then reproduces seekless's new, grew and stale verdicts, and every one of its 23 comparator cases is ported.
- Tokens carry their language family. The first seekless run paired a TypeScript and a Python file that spell out the same US-state list, a copy nobody can share across languages. TS, TSX and JS still compare with each other (jscpd never compares across formats).
- On seekless 60b70948c the scan took 2.3 s at 169 MB, against jscpd's ~25 s. It found all 5 baselined jscpd pairs plus one real `.ts`↔`.tsx` copy. On lorestrom it found one 51-token copy in two test files that jscpd misses at 50: tangle's template-string tokens are finer than Prism's.

## Implications
- Repositories re-measure their copied-code baseline at adoption; the numbers are tangle's, not jscpd's.
- Untracked, non-ignored files are scanned too, so a new copy fails locally before `git add` (jscpd's wrapper read tracked files only).
- Trust floors are run errors (exit 2): a `paths` entry that selects no file, or fewer than `min-files`.

## Related
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — the ratchet that holds the pairs
