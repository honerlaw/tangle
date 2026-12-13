# Cognitive complexity follows sonarjs's per-function model in every language

**Date**: 2026-12-13
**Type**: decision
**Theme**: shape-rules
**Summary**: tangle scores what eslint-plugin-sonarjs 4.2.2 scores (each function its own unit with nesting reset, only `&&`/`and` runs add, JSX short-circuits free, no recursion increment), checked with zero differences over 1,455 TypeScript functions; Python and Rust follow by analogy with no oracle
**Context**: .minerva/work/2026-12-13-complexity-unused-squawk (phase 1, replan 2026-12-13; see git history if the worktree has been cleaned up)

## Context
The proposal first read "SonarSource cognitive complexity" as the whitepaper: nested functions add
to the function around them, every boolean-operator sequence adds, recursion adds. Reading
sonarjs 4.2.2's source showed the shipped rule differs on each point, and sonarjs is what
TypeScript repositories already run and what a parity check can test against. A divergence gate
confirmed it and the unit replanned onto sonarjs's model.

## Decision
- **Units.** Every function, method, closure, lambda and arrow function is scored alone, nesting
  from 0. Code outside every function is not scored. A nested function's increments stay its own.
- **Structural (+1 + nesting).** `if`, loops, `switch`/`match` once, `catch`/`except`, conditional
  expressions. **Flat (+1).** `else if`/`elif`, `else`, labelled `break`/`continue`, each `&&`/`and`
  that starts a run in a logical chain (parentheses seen through). `||`, `or`, `??` and the
  logical assignments never add.
- **Nesting** rises in an `if`'s branches, loop bodies, cases/arms, `catch` bodies and a
  conditional's results, never in tests or loop headers.
- **Free.** Recursion, `try`/`finally`, `?`, comprehensions, match guards, and a JSX short-circuit
  (one operator throughout, no conditional in the chain).
- **Python and Rust by analogy.** Python: `elif` and the `else` of `for`/`while`/`try` add 1,
  `except` is structural, a `lambda` is a unit named by its assignment. Rust: `if let`/`while let`
  are their keywords, a let-chain is a chain of `&&`, `let … else` adds 1, a closure is a unit,
  `?` is free.
- **Report position** is sonarjs's (`getMainFunctionTokenLocation`): the name, a method's key, the
  `function` keyword, or an arrow's `=>`, in UTF-16 columns like every tangle span.

## Implications
- Parity is part of the rule's contract: `crates/tangle-shape/tests/fixtures/cognitive/parity.tsx`
  plus lorestrom (0cf6261) and tryanllm sources, 1,455 functions, compared by position with
  sonarjs at threshold 0, only this rule on and inline config off: 0 differences. The first run
  differed on 4 positions, all a column mismatch from a `’` on the line, which moved the rule
  from byte to UTF-16 columns.
- A sonarjs upgrade that changes scoring is a tangle change, re-checked by the same parity run.
- Python and Rust numbers have no outside oracle; the README says so.

## Related
- [[2026-12-13-decision-tangle-owns-per-function-cognitive-complexity]] — why tangle scores functions at all
- [[2026-12-01-pattern-read-a-lint-rules-exact-count-with-a-sentinel]] — how the parity run reads exact scores
