# How Biome reads override globs

**Date**: 2027-01-01
**Type**: reference
**Theme**: external-tools
**Summary**: Measured on Biome 2.6.11: override `includes` resolve from the config file's directory, `!` negates inside one override, `{a,b}` works but nests not and `[...]` classes are rejected, `**` matches zero directories, and JSON columns count characters
**Context**: .minerva/work/2026-12-31-expo-framework-exemptions (see git history if the worktree has been cleaned up)

## Context
tangle generates Biome `overrides` from its framework table (the *framework requirement* kind).
The Biome docs do not state these details; each was measured on the pinned 2.6.11 binary while
building them, and the first two were found only by running the real tool.

## Facts
- **Base directory.** An override's `includes` are matched relative to the directory of the
  config file, not the working directory. tangle's run config lives in its cache, so it writes
  absolute globs (the project root, escaped, then the glob); the synced `biome.jsonc` sits at the
  root and keeps them relative. Relative globs in the run config silently matched nothing.
- **Negation.** A `!<glob>` entry after positive ones leaves those files out of that override:
  `["modules/**/*.ts", "!modules/foo/**"]` applies to `modules/bar/x.ts` and not to
  `modules/foo/src/t.ts`. An anchored `!/abs/root/...` works too.
- **Dialect.** `{a,b}` alternatives work, nested braces are a config error, and `[...]` character
  classes are rejected (so a literal `[` in a path is written `\[`). Characters to escape in a
  path: `\ * ? [ ] { } !`. `**` matches zero or more directories, and `*` stays inside one.
  A trailing `/**` needs a file part (`/**/*.ts`) to match files.
- **Columns.** `--reporter=json` reports 1-based columns counted in characters (not bytes, not
  UTF-16 units). `noProcessEnv` and `noProcessGlobal` both start at `process`; neither takes an
  option.

## Related
- [[2026-12-14-decision-owned-linters-run-in-hermetic-file-chunks]] — why the run config lives outside the project
- [[2026-12-26-pattern-check-a-reimplementation-against-the-tool-itself]] — how the base-directory fact was caught
- [[2026-12-26-reference-how-prettier-and-biome-read-an-editorconfig]] — other measured Biome 2.6.11 behaviour
