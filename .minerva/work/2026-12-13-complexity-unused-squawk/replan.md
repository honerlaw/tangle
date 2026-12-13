# Replans: complexity-unused-squawk

## Replan 2026-12-13 — `cognitive-complexity` follows sonarjs's per-function model

### Original plan

Approach, Phase 1: scoring "follows the SonarSource Cognitive Complexity whitepaper": nested
functions, closures, lambdas and arrows count toward the enclosing function with nesting +1; each
function at the top level of a file, class/impl/trait body or module is its own unit; each sequence
of like boolean operators is +1 (`a && b || c` is +2); a direct recursive call is +1; Python scores
comprehension `if`/`for` clauses. Success criteria: the whitepaper's worked examples reproduce
exactly in each language, and TypeScript parity with `eslint-plugin-sonarjs` 4.2.2 at threshold 0
over "every top-level function" with zero differences.

### What changed

Reading sonarjs 4.2.2's rule source (`cjs/S3776/rule.js`, `helpers/jsx.js`) before writing any
code showed it does not score whitepaper semantics. What it reports per function is: every function
(declarations, expressions, arrows, methods, nested callbacks) is its own unit with its own score;
control-flow nesting starts at 0 in every function and a nested function's increments are not added
to its enclosing function; only `&&` starts a scored boolean sequence (`||` and `??` never score); no
recursion increment; a JSX short-circuit (`{cond && <X/>}`, a same-operator chain directly in a JSX
expression container) is free. The two success criteria therefore contradict each other for
TypeScript, and the Approach as written would fail parity. A divergence gate (Skeptic) confirmed the
claims against the source and that this is load-bearing.

### New plan

- **One scoring model for all three languages: sonarjs 4.2.2's per-function model.** Every function,
  method, closure, lambda and arrow function is its own unit with nesting starting at 0. Increments:
  `if` structural (+1 + nesting); `else if` +1; `else` +1; loops, `switch`/`match` (once per
  statement), `catch`/`except` and conditional expressions structural; labelled `break`/`continue`
  +1; each `&&`/`and` that starts a new operator run in a flattened logical chain +1 (parentheses
  are seen through; `||`, `or` and `??` never score); no recursion increment. Nesting nodes: an
  `if`'s consequent and non-`if` alternate, loop bodies, each `switch` case / `match` arm, a `catch`
  body, a conditional's consequent and alternate — never a test or a loop header.
- Python: `elif` = `else if`; `match` = `switch`; `a if c else b` structural; `except` = `catch`;
  `for`/`while` `else` clauses +1 like `else`; comprehensions and generator expressions are not
  scored (as array methods are not in JS); `lambda` is a unit. Rust: `if`/`if let`, `else`, `match`
  (once), `loop`/`while`/`while let`/`for`, closures are units, labelled `break`/`continue` +1, `?`
  not scored. TypeScript/JavaScript: JSX short-circuits are free exactly as sonarjs decides it (a
  mixed-operator chain or one holding a conditional scores normally).
- Unit names for messages and fingerprints: the declared or bound name (`f`, `const f = () => …`),
  `Class.method`, an object-literal method as `holder.key`, `Type::method` in Rust, and an anonymous
  function as `<enclosing unit>/<anonymous #k>` (k counts anonymous units in source order within the
  same enclosing unit). Known limitation, documented: inserting or reordering an anonymous callback
  within its enclosing unit renames later ones, which can make a baseline entry stale.
- Success criteria replaced: (a) "the whitepaper's worked examples, translated into each language,
  score what sonarjs 4.2.2 gives their TypeScript versions, as unit tests"; (b) "TypeScript parity,
  zero differences: on lorestrom's TypeScript sources plus a committed fixture set (nested callbacks
  followed by more control flow in the enclosing function, deep nesting, mixed `&&`/`||`/`??`
  chains with and without parentheses, JSX short-circuits mixed and unmixed, labelled jumps,
  recursion), every function's tangle score equals the score `eslint-plugin-sonarjs` 4.2.2's
  `cognitive-complexity` reports at threshold 0 (a function it does not report scores 0); the
  comparison script and output are recorded in the scratchpad". The README states the model is
  sonarjs's (per function, `&&`-only sequences — `a || b || c` scores 0 — no recursion), that Python
  and Rust follow the same model without an external oracle, and that the per-file `complexity`
  score behind `hotspots` is a different, unchanged model whose numbers do not agree with it.
- Unchanged: rule id, options, default `max` 15, finding shape and `Finding.metric`,
  `[external.squawk]`, Phase 2, every other criterion.
