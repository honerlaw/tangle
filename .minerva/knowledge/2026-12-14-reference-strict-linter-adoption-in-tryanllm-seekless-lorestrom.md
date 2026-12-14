# What tangle-owned Ruff, ty and Biome find in tryanllm, seekless and lorestrom

**Date**: 2026-12-14
**Type**: reference
**Theme**: adoption
**Summary**: Phase 1 adoption on scratch copies: every lint setting mapped or dropped, then 139 / 117,677 / 5,457 findings baselined, dominated by style rules no repository had on
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 1; see git history if the worktree has been cleaned up)

## Context
Phase 1 moves Ruff, ty and Biome into tangle's catalog, under configs tangle writes (every stable
rule at error). Each consumer was ported on a scratch clone: `tangle.toml` edits, `tangle sync`,
deleting the old configs and tool dependencies, then `tangle baseline`. Clones: tryanllm 47f328c,
seekless a2e8ee25c, lorestrom 0cf6261.

## Finding
**Mapping.** Each setting became one of four things:
- **Fact.** Formatter style went into `format`: indent, width, quotes, semicolons, trailing commas,
  arrow parentheses. Biome's `noReactNativeRawText` skip list and isort's `known-first-party` went
  into `rule-options`. Values keep the tool's own spelling (`semicolons = "asNeeded"`); a wrong
  value only fails at `tangle check`.
- **Cited exemption.** seekless's 9 Biome overrides and 2 Ruff per-file-ignores each became one
  `[[exemptions]]` entry, using brace globs for path lists. They exempt 1,378 findings.
- **Scope.** seekless's `**/seed-data/**` (linter and formatter off) and lorestrom's
  `tooling/lint-fixtures` went into tangle's `exclude`. The other Biome `files.includes` negations
  were already git-ignored, or not JS/TS.
- **Dropped loosening.** Its findings are baselined:
  - tryanllm: `noNonNullAssertion` off.
  - lorestrom: linter disabled entirely.
  - seekless: Ruff `E501` and `PERF203` ignored, `[tool.ty.rules] unresolved-import = "ignore"`,
    ty's `src.include = ["src"]` (tests are now type-checked), and Biome's `files.includes`
    restricted to `packages/` (`.claude/skills`, `videos/`, `.minerva/work` scripts are now linted).
- **Lost tightening.** seekless set pylint `max-statements = 30`; tangle keeps Ruff's default of 50.
  Its other thresholds (mccabe 12, max-args 6) were looser than the defaults and now fail.

**Counts** (no run error and `external-config` clean in each, after the port). They are from the
final Phase 1 binary. The seekless Ruff count includes 34 `ruff/format` findings, which appeared once
the format parser read Ruff 0.17's output. The baseline column is every finding `check --no-baseline`
reports, tangle's own rules included.

| Repository | Ruff | ty | Biome | Baseline |
|---|---|---|---|---|
| tryanllm | — | — | 137 | 139 (2 are new osv advisories) |
| seekless | 49,637 | 5,112 | 62,423 | 117,677 (15.7 MB) |
| lorestrom | — | — | 5,430 | 5,457 |

An earlier measurement found 1,432 fewer Biome findings in seekless and 194 fewer in lorestrom.
Back then, rules in an enabled domain ran at Biome's default severity, and that default is warn or info
for, among others, `noJsxPropsBind` (618 in seekless), `useComponentExportOnlyModules` (196),
`useConsistentTestIt` (180) and `noLeakedRender` (163). Listing every rule of an enabled domain at error
surfaced them.

**What dominates.** Most findings come from rules no repository had on:
- Ruff:
  - S101 (assert in tests): 14,281
  - ANN*: about 13,000
  - D1*: about 7,000
  - CPY001: 3,387
- Biome:
  - useBlockStatements: 11,477
  - useNamingConvention: 9,484
  - noTernary: 7,588
  - noMagicNumbers: 5,831
  - useConsistentTypeDefinitions: 3,947

## Implications
- "Every stable rule" means adopting a repository is mostly baselining. In seekless the baseline
  file grows to 15.7 MB.
- Some of the rules flooding the counts restrict style rather than catch bugs (`noTernary`, `S101`
  under pytest, `CPY001`). Excluding them would need a new exclusion kind, decided on its own;
  meanwhile a repository can exempt one per path with a cited reason.
- Formatter values are passed through unchecked. Validating them at `tangle sync` would surface a
  typo sooner.

## Related
- [[2026-12-04-reference-what-adopting-tangle-leaves-in-each-consumer-repo]] — the pre-adoption measurement of the same repositories
- [[2026-12-14-decision-owned-linters-run-in-hermetic-file-chunks]] — how these runs are scheduled, and their timing
