# Every built-in rule runs at a strict default, and lowering one needs a citation

**Date**: 2026-12-25
**Type**: decision
**Theme**: shape-rules
**Summary**: With no config the shape and unused rules and ESLint run at strict defaults; a severity below error needs a reason citing a record
**Context**: .minerva/work/2026-12-25-strict-by-default (see git history if the worktree has been cleaned up)

## Context
Eight rules stayed off until their section existed, because "no default fits every repo". The user
asked for everything to default to extremely strict. A repository that configured nothing got the
import graph and the linters, and no word that the rest was off.

## Finding
- **Defaults:** one exported function per file, 200 lines of code, 100 copied tokens, cognitive
  complexity 15, and the four unused/undeclared rules. The user approved these numbers.
- **Per key:** a section replaces only the keys it writes. A default `exclude` (index files for
  `one-export`, tests for `copied-code`) ends as soon as `exclude` is written.
- **An empty selection is an error only when the repository wrote it.** A written `paths` that selects
  nothing, or a written `exclude` that leaves nothing, fails; what only defaults leave out is clean.
  Otherwise a new repository holding one `index.ts` could not run tangle at all.
- **Off, warning and note need a cited `reason`,** as `enabled = false` does for a tool. Uncited, the
  rule runs at error. The finding is about the config, so it is reported under every `--only`.
- **`.minerva/` is skipped by its fixed name,** not by the configurable `records` list: that list would
  otherwise be an off-switch with no citation (`records = ["src/"]`).
- **ESLint is detected** from flat configs where a `package.json` declares it, and its warnings are
  findings. Its rules stay the repository's.

## Implications
- A new built-in rule should ship on, with a default measured on real repositories first: the
  thresholds here were run over three before release.
- Making a rule skip more files is a breaking change under the exact ratchet: baseline entries go
  stale and exemptions go unused. The upgrade notes must say so.
- Rules that need a declaration (`layers`, `banned-edges`, `independence`) stay silent without one.

## Related
- [[2026-12-25-decision-what-runs-a-file-is-read-from-conventions-and-the-files-that-name-it]] — what made the unused rules quiet enough to run by default
- [[2026-12-25-decision-outside-linters-are-detected-and-their-failures-are-findings]] — the detected-failure model ESLint follows
- [[2026-12-04-pattern-a-run-filter-must-not-narrow-meta-findings]] — why the uncited switch is computed from the config
