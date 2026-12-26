# Code that repeats another tool's behaviour is checked by that tool, on generated input

**Date**: 2026-12-26
**Type**: pattern
**Theme**: external-tools
**Summary**: Reviews kept finding wrong values in the import until generated layouts were compared with the real tools; what the generator leaves out stays broken
**Context**: .minerva/work/2026-12-25-import-linter-configs (see git history if the worktree has been cleaned up)

## Context
`tangle import` works out the style Prettier or Biome gives each script. Sixteen rounds of verification and
review followed the first version, and several fixes broke a layout nearby.

## Finding
- **Generated comparison ended the cycle, reading did not.** Random repositories were run through the import
  and through the real tool (`prettier.resolveConfig`, `biome format`), and the results compared by value.
- **Each miss was something the generator left out:** nested `.editorconfig`s, then more than one script, then
  odd spellings, then Biome. An excuse in the comparison ("a nested file sets this key") hid a regression too:
  excuse a difference only when the right value could not have come from what is read.
- **Fixes that keep breaking neighbours mean the model is wrong.** Reading the root file through one script
  that stood for all the others needed a new rule each round. Working out every script's whole style, as the
  tool does, and comparing by value needed none.
- **A fix past the acceptance point costs a full round.** One for a rare layout, made after everything was
  accepted, dropped the style of an ordinary one and was reverted.

## Implications
- Before porting a tool's behaviour, write the comparison with the tool, and list what its generator leaves
  out. Small value spaces can be covered whole (711 cases across three Prettier versions took 30 seconds).
- The scripts were kept out of the repository because they need three Prettier versions installed. The cases
  that mattered are tests in `crates/tangle-external/tests/import_*.rs`.

## Related
- [[2026-12-23-pattern-universal-claims-in-docs-fail-against-the-binary]] — the same lesson for docs
- [[2026-12-26-reference-how-prettier-and-biome-read-an-editorconfig]] — what the comparison measured
