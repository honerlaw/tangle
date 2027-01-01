# How oxlint and tsgolint pick projects and files

**Date**: 2026-12-31
**Type**: reference
**Theme**: external-tools
**Summary**: Measured on oxlint 1.100.0 and tsgolint 7.1.2000: the tsconfig walk, skipped names, glob anchoring and failure shapes tangle's planner depends on
**Context**: .minerva/work/2026-12-31-own-oxlint-type-aware (see git history if the worktree has been cleaned up)

## Context
None of this is in the tools' documentation. tangle's planner (`oxlint/walk.rs`, `oxlint/run.rs`) repeats
it, so a new version of either tool has to be measured again.

## Finding
- **`--tsconfig` does not reach tsgolint.** For each file it takes the nearest `tsconfig.json` above. If that
  one, or a project it references, includes the file, the file is judged there; else the next one up;
  else an inferred project with no `types`, where findings are false.
- **A tsconfig under another name** (`tsconfig.test.json`) is found only when a `tsconfig.json` references it.
- **Names with `.min.`, `-min.` or `_min.`** are skipped silently, even when given on the command line.
  Case counts.
- **Globs.** In `overrides.files` a pattern without a slash matches at any depth, and `./a.ts` anchors it.
  `ignorePatterns` follows gitignore: `/a.ts` anchors, `./a.ts` matches nothing.
- **Failures.** A tsconfig it cannot load is a `tsconfig-error` diagnostic and that project is not
  linted. A request tsgolint refuses makes oxlint print text and no JSON. A file that is not UTF-8 is a
  diagnostic with no file name.
- **`eslint-disable` silences oxlint** unless `respectEslintDisableDirectives` is false.
- **tsgolint has no `--version`,** and its GitHub release has no files: npm is the source.

## Implications
- tsc has a gap oxlint does not: `@ts-ignore` and `@ts-expect-error` are looked for only under the directory
  of each tsc project. In a project that includes files outside it (`config/tsconfig.app.json` with
  `"include": ["../src"]`) an uncited one is not reported. For oxlint tangle also scans the files it
  hands over; tsc picks its own files, so tangle does not have that list.

## Related
- [[2026-12-31-decision-tangle-owns-oxlint-for-type-aware-rules-only]] — what the planner is for
- [[2026-12-26-pattern-check-a-reimplementation-against-the-tool-itself]] — how these were established
