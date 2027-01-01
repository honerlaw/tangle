# tangle owns oxlint, for its type-aware rules only, on TypeScript 6 and later

**Date**: 2026-12-31
**Type**: decision
**Theme**: external-tools
**Summary**: Type-aware TypeScript rules come from a pinned oxlint and tsgolint under a config tangle writes, on by default for tsc projects that lock TypeScript 6+
**Context**: .minerva/work/2026-12-31-own-oxlint-type-aware (see git history if the worktree has been cleaned up)

## Context
typescript-eslint refuses to load on TypeScript 7, so a repository there had no type-aware rules
(issue #26). Biome has none that read TypeScript's types.

## Finding
- **Owned, not the repository's install.** Running the repository's own oxlint would have given nothing
  by default. Driving `tsgolint headless` alone would have meant writing the directive handling, rule
  options and report that oxlint has, with no editor to match.
- **Only the type-aware rules.** All 60 stable ones are at error, less seven: four duplicate a Biome
  rule, two contradict one, and `prefer-readonly-parameter-types` rejects every library type. Adding
  oxlint's syntactic rules would report the same problems as Biome a second time.
- **TypeScript 6 is the gate.** tsgolint applies TypeScript 7's semantics whatever is installed. Under
  5.x, `process` or `node:fs` becomes an error type and every use a false `no-unsafe-*` finding. 6 has
  the same defaults as 7. `[external.oxlint] projects` opts an older project in.
- **Installed packages are a condition too,** for the same reason: an import that does not resolve is an
  error type. A project that fails tsc's own install check is not linted.

## Implications
- Raising oxlint or tsgolint can add rules. Regenerate `catalog/oxlint-rules.json` with
  `scripts/pin-tools.py`; a test fails until each new rule is at error or excluded with a kind. Test a new
  rule against Biome and tsc together before it ships.
- oxlint and tsgolint are separate releases of one protocol: raise them together.
- The repository's own oxlint (other rules, `jsPlugins`) is kept by a cited `enabled = false`.

## Related
- [[2026-12-14-decision-owned-linters-run-in-hermetic-file-chunks]] — the model for an owned linter; oxlint is not chunked, because each process loads its projects again
- [[2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag]] — the same settlement with tsc, which `dot-notation` follows
- [[2026-12-25-decision-outside-linters-are-detected-and-their-failures-are-findings]] — the detected-failure model
