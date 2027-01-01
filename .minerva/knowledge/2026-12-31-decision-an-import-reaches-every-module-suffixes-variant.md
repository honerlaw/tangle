# An import reaches every variant `moduleSuffixes` puts behind it

**Date**: 2026-12-31
**Type**: decision
**Theme**: typescript-resolution
**Summary**: Under tsconfig `moduleSuffixes` one import has an edge to every platform's file, whatever platform the importer is for
**Context**: .minerva/work/2026-12-31-react-native-module-suffixes (see git history if the worktree has been cleaned up)

## Context
React Native projects put `x.ios.ts` and `x.android.ts` behind `./x`. TypeScript picks the first
that exists and Metro picks one per platform, so a graph with one target per import calls the
others unused and misses their cycles and banned imports (#28).

## Finding
- **Resolve once, then look beside the match.** Resolving once per suffix and joining the results
  reaches files no platform loads: with `x.ts` and `x/index.ios.ts`, a pass for `.ios` alone finds
  the directory's file. The one addition is what the import finds without suffixes, because a
  platform with no variant loads that (`x/index.ts` beside `x.android.ts`).
- **The importer's platform is not used.** `a.ios.ts` importing `./b` also reaches `b.android.ts`, so
  a cycle can be reported that no platform has. The list does not say what a suffix means (`.native`
  serves iOS and Android both), and guessing would drop real edges and report used files as unused.
  A file importing its own name is the exception: it finds itself.
- **`./x.ios` names one file.** It is told apart by resolving again without suffixes: the same file
  means the suffix was written out.

## Implications
- `Resolution::Variants` carries several targets. Code that tests `if let Resolution::Internal`
  silently ignores it; use `Resolution::modules()`.
- In `reexports.rs` a search for a name's provider must remember modules already searched in vain.
  A fresh set per `export *` is correct and made nested barrels 50 times slower.
- tangle selects a referenced project with its own reading of `include`, not oxc's, so the answer is
  the same before and after an install.

## Related
- [[2026-11-29-reference-oxc-resolver-usage]] — the resolver options the suffixed ones are built from
- [[2026-11-29-bug-uninstalled-tsconfig-base-breaks-oxc-resolution]] — why tangle reads tsconfigs itself
- [[2026-12-13-decision-unused-code-follows-knips-model-from-the-graph-manifests-and-lockfile]] — the unused rules these edges feed
