# The cognitive-complexity scorer reimplements sonarjs's behaviour without its source

**Date**: 2026-12-23
**Type**: reference
**Theme**: shape-rules
**Summary**: `cognitive/` mirrors sonarjs 4.2.2 scoring; token comparison with non-MIT upstream found no copied text
**Context**: .minerva/work/2026-12-23-mit-license (see git history if the worktree has been cleaned up)

## Context
Before the MIT license text was added, reviewers asked whether any code in the repository came
from a differently licensed source. `crates/tangle-shape/src/cognitive/` was the one candidate:
it follows `eslint-plugin-sonarjs` 4.2.2's cognitive-complexity rule and was written after
reading that rule's source.

## Finding
- **Upstream is not MIT.** The files of `eslint-plugin-sonarjs` 4.2.2 carry a Sonar
  Source-Available License v1 header, and its `package.json` says `LGPL-3.0-only`.
- **tangle's scorer is a Rust walker over tree-sitter** that reproduces the scoring behaviour and
  the report position. It is held to upstream by a parity run, not by shared code.
- **A comparison found no copied text.** Every identifier of eight or more characters and every
  comment line in upstream `cjs/S3776/rule.js`, `cjs/helpers/jsx.js` and `cjs/helpers/location.js`
  was looked for in `score.rs` and `mod.rs`. No comment line is shared. The shared identifiers
  are ordinary words, `SonarQube`, and two upstream function names that tangle's doc comments
  cite: `getMainFunctionTokenLocation` and `flattenJsxShortCircuitNodes`. Two reviewers who read
  both sides also saw no copied code.
- **`crates/tangle-shape/tests/fixtures/cognitive/parity.tsx`** holds two short functions its
  comments call "the whitepaper's" examples, from SonarSource's cognitive-complexity paper. It is
  a test fixture and ships in no release artifact.
- The repository vendors no third-party source files.

This is a record of what was checked, not legal advice.

## Implications
- When the scorer follows a sonarjs upgrade, describe the behaviour in tangle's own words and
  code. Do not paste upstream source or comments.
- The parity fixtures are tangle's own, apart from the two whitepaper examples.

## Related
- [[2026-12-13-decision-cognitive-complexity-follows-sonarjs-per-function-model]] — the model this code implements
- [[2026-12-13-decision-tangle-owns-per-function-cognitive-complexity]] — why the scorer lives in tangle
- [[2026-12-23-decision-tangle-is-mit-licensed-and-every-package-carries-the-text]] — the license decision this check supported
