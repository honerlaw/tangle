# Replan log: 2026-12-31-own-oxlint-type-aware

## 2026-12-31 — Judge oxlint's directives in the files oxlint is handed

**Original plan**: `oxlint-disable` comments are held to the citation rule through the tool's `scope`, the directories its projects sit in, as tsc's are. The strict flags reach tsgolint through a map keyed by each tsconfig's resolved path.
**What changed**: The Verifier and the code review each reproduced an uncited `oxlint-disable` that silences a finding unreported: a project that includes files outside its own directory (`config/tsconfig.app.json` with `"include": ["../src"]`, referenced by a root solution file) has them linted but not scanned, so criterion 7 is unmet. The composite clause of criterion 4 has no test that can fail. The review also reproduced: a tsconfig with a byte-order mark is "not JSON" to tangle though tsc reads it; a `tsconfig.json` that is a symlink misses the strict flags, because tsgolint asks for it by the name it found; a repository's own root `.oxlintrc.json` gets the generic "differs from what `tangle sync` writes" message, whose advice overwrites it. And `--only oxlint` is an "unknown rule" when every project was left out, which hides the note saying why.
**New plan**:
1. The directive scan for oxlint covers the projects' directories, as now, plus every file its planned jobs are handed. Keeping the directories means a project that could not be evaluated still has its directives judged, so its baseline entries do not go stale. Other tools keep their directory scope. (tsc's `@ts-ignore` has the same gap in this layout since before this unit; tangle does not know tsc's file set there, so it stays out and is recorded.)
2. The tsconfig reader drops a leading byte-order mark.
3. The override map holds each project under both its resolved path and its path under the resolved root.
4. A root `.oxlintrc.json` without the generated marker gets the oxlint message (delete it, or keep it with a cited `enabled = false`); one with the marker keeps the drift message.
5. `oxlint` is a valid `--only` name whenever tsc projects were considered for it, so the run shows the note. Only the name check changes: no rule is added, so `oxlint/` baseline entries and exemptions are not judged by a run that never ran it.
6. Tests that fail without each change, plus the indexed reads in both the composite and the referencing project, and oxlint's own test of an installed version that differs from the lock.
Criterion 6 is reworded: with tsc on, a full run ends with tsc's own "not installed" error, as before; the finding shows under `--only oxlint` and where tsc is switched off. Criterion 7 gains "in every file handed to oxlint, whatever directory its project is in". The approach does not change.
