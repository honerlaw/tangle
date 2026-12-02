# Tree-sitter ends a comment at a NUL byte

**Date**: 2026-12-01
**Type**: constraint
**Theme**: parsing
**Summary**: A NUL in a comment cuts the comment node short; replace NUL with a space before parsing
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
`file-length`'s code-line count differed from ESLint's on 1 of 10,858 seekless files: `compute-role-signature.ts`, which holds literal NUL bytes in a comment and a string.

## Finding
- Tree-sitter's lexers treat `\0` as end of input. The TypeScript grammar ended the comment node at the NUL, and the rest of that line read as code (20 lines counted where ESLint counted 19).
- `tangle-shape`'s `Lang::parse` replaces NUL with a space before parsing. A space is the same width, so every byte offset and span stays put.
- The import graph was not affected. A NUL inside a comment ahead of an import still left the import found, because the damage stays on that line.

## Implications
- Any new tree-sitter consumer that counts lines, comments or tokens should parse through `Lang::parse`, or apply the same replacement.

## Related
- [[2026-12-01-pattern-read-a-lint-rules-exact-count-with-a-sentinel]] — the per-file comparison that surfaced it
