# Proposal: complexity-unused-squawk

**Date**: 2026-12-13
**Status**: Draft

## Goal

tangle gains the three checks a consumer (tryanllm's strict-static-analysis unit) needs so that
`tangle check` is its single static-analysis gate, with no knip and no standalone squawk:

1. a per-function **`cognitive-complexity`** rule (SonarSource cognitive complexity) for
   TypeScript/JavaScript, Python and Rust;
2. an **unused-code** rule family over the import graph: unused files, unused exports and unused
   or undeclared npm dependencies;
3. **squawk** (Postgres migration linter) in the pinned, checksum-verified outside-linter catalog
   as `[external.squawk]`.

Each ships in a tangle release cut by semantic-release on merge to `main`.

## Why

The owner wants every mechanically checkable convention enforced through one gate with one
exemption and baseline discipline. Today tangle scores complexity once per file (for
`hotspots`); per-function complexity was a declared non-goal ("stays in ESLint and Ruff",
`.minerva/work/2026-11-29-tangle-conventions-engine/proposal.md`; README "Per-function
complexity is a linter's job"). The owner has now decided per-function complexity belongs in
tangle, so one rule covers all three languages with tangle's exemptions and baseline instead of
three linters' inline suppressions. Dead code and migration safety have no tangle equivalent;
without them a consumer runs knip and squawk beside tangle, which is the two-tool-chain outcome
tangle exists to avoid.

## Approach

One work unit, shipped in **two phases**, one PR each. semantic-release cuts a minor release
from each merge (`feat:` commits), so Phase 1 is usable before Phase 2 lands. Each phase's PR
documents, self-enables and records only what that phase ships.

### Phase 1 — `cognitive-complexity` and `[external.squawk]`

**`cognitive-complexity`** (new shape rule in `crates/tangle-shape/src/cognitive.rs`; family
`shape`; off until configured, like the other shape rules):

- Options: `paths`, `exclude`, `max` (default 15, SonarSource's default).
- Scoring follows `eslint-plugin-sonarjs` 4.2.2's per-function model in all three languages
  (see `replan.md`, 2026-12-13): every function, method, closure, lambda and arrow function is
  its own unit with nesting starting at 0, and a nested function's increments are not added to
  its enclosing function.
  - Structural (+1 + nesting): `if`, loops, `switch`/`match` (once per statement),
    `catch`/`except`, conditional expressions. +1 without nesting: `else if`, `else`, labelled
    `break`/`continue`, and each `&&`/`and` that starts a new operator run in a flattened logical
    chain (parentheses seen through). `||`, `or` and `??` never score; there is no recursion
    increment.
  - Nesting nodes: an `if`'s consequent and non-`if` alternate, loop bodies, each `switch` case /
    `match` arm, a `catch` body, a conditional's consequent and alternate.
  - Python: `elif` = `else if`; `match` = `switch`; `a if c else b` structural; `except` =
    `catch`; loop `else` clauses +1; comprehensions are not scored; `lambda` is a unit. Rust:
    `if`/`if let`, `else`, `match` (once), `loop`/`while`/`while let`/`for`, closures are units,
    labelled `break`/`continue` +1, `?` not scored. TypeScript/JavaScript: JSX short-circuits
    are free exactly as sonarjs decides it.
  - TypeScript/JavaScript scoring matches sonarjs exactly (the parity criterion below). Python
    and Rust have no external oracle: their tables rest on fixtures, and the README says so. It
    also says the per-file `complexity` behind `hotspots` is a different, unchanged model.
- One finding per function over `max`, at the function's name, message
  `` `<qualified name>` has cognitive complexity N (max M) ``. Fingerprint = file + qualified
  name (`Class.method`, `Type::fn`), never the line, so edits elsewhere keep a baseline entry
  stable. The finding carries its score as `Finding.metric`, so the exact ratchet
  (`2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet`) treats a higher score
  as worsened and a lower one as a stale entry for `tangle baseline --lower`. Two same-named
  functions in one file share a fingerprint and are held by the baseline entry's `count`.
- Reuses `tangle-shape`'s `Lang` and parse in the existing rayon pool; like the other shape
  rules it parses each file it selects (see replan 2026-12-13, performance).
- A renamed or moved function is a new fingerprint (the old baseline entry goes stale and the
  new one is a new finding). Same-named functions in one file share one entry: its `count` is
  how many exceed `max`, and its metric is the highest score among them, so either more of them
  or a higher top score worsens it.
- The per-file `complexity` score and `hotspots` are unchanged: no existing number or
  fingerprint moves.

**`[external.squawk]`** (catalog + adapter in `crates/tangle-external`):

- `scripts/pin-tools.py` pins squawk 2.75.0 from its GitHub release (`squawk-darwin-arm64`,
  `squawk-darwin-x64`, `squawk-linux-musl-x64`, `squawk-linux-musl-arm64`; raw binaries, no
  archive, which the pinner's `binary_in` already handles). Upstream publishes no checksum file,
  so `checked = "measured"`.
- Runs at its strictest with a tangle-written config (every rule on), per
  `2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle`. Options are
  repository facts only, validated when the config is read: `paths` (default `["**/migrations/**/*.sql"]`), `pg-version` (passed to
  `--pg-version`), and **`assume-in-transaction`, required with no default**, because it changes
  which findings fire and only the repository knows whether its runner wraps each migration in a
  transaction (Drizzle's does).
- Findings `squawk/<rule>` at the reported line, parsed from squawk's JSON reporter.
- `external-coverage` counts `*.sql` files under squawk's `paths` only, so a repository with
  other SQL (seeds, SQLite) gets no new coverage findings. As for every outside tool today,
  configuring `[external.squawk]` alone turns on `external-coverage` for every other covered
  file type (workflows, shell, Dockerfiles…); the README says so and a fixture covers it.
- `tangle tools fetch/verify/list` include it.

### Phase 2 — unused code

**Graph model change (`tangle-core`):** `Module` gains the module's exported bindings (name,
type-only flag, and for `export { a as b }` the local binding it aliases), filled from the
TypeScript extractor's `exported`/`defined` facts that `analyze.rs` currently drops after the
build. Edges gain, per imported name, the binding it reaches **after** re-exports are followed,
so an import of `b` through a barrel's `export { a as b } from './x'` marks `x`'s `a` used. Both
new fields are `#[serde(skip)]`: tangle uses them internally and never serializes them, so
`tangle graph` output, every existing rule's findings and every consumer's baseline stay
byte-identical (decided by the owner, 2026-12-13).

New graph rules in `crates/tangle-rules/src/unused.rs`, family `unused` for `--only`, each off
until configured:

- **`unused-file`** (all three languages): a module not reachable from an entry over any edge
  kind (a file imported only for types is used). Entries:
  - automatic: test files (the `tests` list); npm `main`/`module`/`exports`/`bin` targets of
    every workspace package; project files named as arguments in a package's `scripts`
    (`tsx src/main.ts`); Cargo targets (`src/main.rs`, `src/lib.rs`, `src/bin/*.rs`,
    `tests/*.rs`, `benches/*.rs`, `examples/*.rs`, `build.rs`); Python `__main__.py`,
    `conftest.py` and `[project.scripts]` targets;
  - configured: `entries = [globs]` (config files, framework file-routes such as
    `apps/web/src/app/**`).
- **`unused-export`** (TypeScript/JavaScript): an exported binding (values and types) of a
  non-entry module that no edge reaches after re-exports are followed. A whole-module import
  (`*`, namespace, `require`, `import()`) uses every export of its target. Entry modules'
  exports are public API and never reported.
- **`unused-dependency`** / **`undeclared-dependency`** (npm): per workspace package (nearest
  `package.json`), **from manifests and the committed lockfile only: `node_modules` is never
  read**, so a project gives the same result installed or not (`2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state`;
  decided by the owner, 2026-12-13). A declared dependency (`dependencies`, `devDependencies`,
  `optionalDependencies`, `peerDependencies`) is used when a module of the package imports it;
  when a command word in the package's `scripts` equals its name, its last path segment
  (`@biomejs/biome` → `biome`, `@onerlaw/tangle` → `tangle`) or a command in a small built-in
  table (`typescript` → `tsc`, `tsc`; extended only by tangle releases); when it is `@types/x`
  and `x` is used or listed in a tsconfig `types`; or when its name is a whole string value in a
  JSON config file in the package directory (`app.json` plugins, `tsconfig*.json` `extends`,
  `biome.json`…); or when it is a peer dependency (optional peers included, peers of peers
  followed) of a used dependency, read from the committed `package-lock.json`/`npm-shrinkwrap.json`
  (Node's lookup from the package directory) or `pnpm-lock.yaml` (the importer's resolved version);
  with no lockfile, or yarn's, there is no peer source (replan 2026-12-13, "peer dependencies
  come from the committed lockfile"). Anything else used only by a tool is a cited exemption. An imported external package
  declared neither in the nearest `package.json` nor in the workspace root's is undeclared. Node
  built-ins are never undeclared.
- Anything else a repository keeps on purpose is a tangle exemption citing a record; there is
  no ignore list.

### In each phase

- README: rule table, configuration examples; Phase 1 replaces "Per-function complexity is a
  linter's job" and documents the Python/Rust oracle caveat.
- tangle enables the phase's new rules on itself (`tangle.toml`), holding existing overages in
  `tangle-baseline.json`.
- Records in `.minerva/knowledge/`: Phase 1 — per-function complexity in tangle (linking the
  2026-11-29 conventions-engine non-goal it reverses), scoring semantics and deviations, the
  squawk transaction option; Phase 2 — the unused-code entry and usage model.

### Non-goals

- Unused exports for Python and Rust; Python (`pyproject.toml`) and Cargo dependency checks.
- Auto-fix of any kind.
- knip's plugin system beyond the automatic entries and usage sources listed above.

## Success criteria

- `cargo test --workspace` and `cargo clippy --all-targets -- -D warnings` pass; tangle's CI
  (`tangle check .` on itself, with the rules that exist in that phase enabled) is green on each
  phase's PR.
- `cognitive-complexity`: the whitepaper's worked examples, translated into each language, score
  what sonarjs 4.2.2 gives their TypeScript versions (`sumOfPrimes` 7, `getWords` 1, …), as unit
  tests; each increment kind has a two-sided fixture (counted / not counted), including `&&`
  versus `||`/`??`, JSX free versus mixed, no recursion increment and nesting reset in a nested
  function.
- TypeScript parity, **zero differences**: on lorestrom's TypeScript sources plus a committed
  fixture set (nested callbacks followed by more control flow in the enclosing function, deep
  nesting, mixed `&&`/`||`/`??` chains with and without parentheses, JSX short-circuits mixed
  and unmixed, labelled jumps, recursion), every function's tangle score (run with `max = 0`)
  equals the score `eslint-plugin-sonarjs` 4.2.2's `cognitive-complexity` reports at threshold
  0, with only that rule enabled and inline config off (a function it does not report scores 0),
  joined by the function's start position. The comparison script and its output are recorded in
  the scratchpad.
- squawk: `tangle tools fetch squawk` checks the measured hash on download, and every
  `tangle check` re-hashes the cached binary; a tampered cached binary fails
  `tangle tools verify` and `tangle check`. A fixture migration adding a `NOT NULL` column
  without a default fails `tangle check` with a `squawk/` finding and a safe one passes.
  Configuring squawk without `assume-in-transaction` is a configuration error.
- squawk on tryanllm's real migrations (`packages/db/migrations/*.sql`, drizzle-kit generated)
  runs, and every finding is listed in the scratchpad with its disposition: fixed in tryanllm's
  schema by its own unit, or an exemption citing a record.
- Unused code, knip parity: on scratch copies of tryanllm and lorestrom, every knip finding of
  the kinds this unit covers (files, exports, types, dependencies, unlisted) is reported by
  tangle (knip ⊆ tangle). Every tangle finding knip does not report is listed in the scratchpad
  and is a true positive (the file, export or dependency is really unused) — otherwise tangle
  is fixed.
- Unused code, fixtures: two-sided fixtures for `unused-export` through a barrel
  (`export * from`), an aliased re-export (`export { a as b } from`), a namespace import and a
  type-only export; for `unused-file` entries per language (npm targets and `scripts` arguments,
  Cargo targets, Python `__main__.py`/`conftest.py`/`[project.scripts]`).
- Graph stability: on tangle's own fixtures and on a lorestrom scratch copy, `tangle graph`
  JSON and every existing rule's findings are byte-identical before and after Phase 2.
- Unused code, adoption: on a scratch copy of tryanllm, `tangle check --only unused` reaches
  zero findings with only `entries` globs plus at most five cited exemptions, after removing
  what is truly unused.
- Each phase's merge produces a GitHub release with every asset (tarballs, npm packages, wheels,
  `SHA256SUMS`), and tryanllm installs it by URL.
- Performance on seekless (8 cores; replan 2026-12-13, "the performance criterion states the new
  rule's parse cost"): medians of 5 runs after a discarded warm-up, release build, same machine
  and scratch copy, of `tangle check --only graph,shape,declarative`, against the pre-Phase-1
  baseline of 5.0 s. Existing configuration, no new rule configured: at most 5.5 s after each
  phase. After Phase 1, with `[rules.cognitive-complexity]` on every file: at most 6.25 s. After
  Phase 2, with that plus Phase 2's rules: at most 6.75 s. Every configuration within 15 s.

## Phases

1. **Function complexity and squawk** — `cognitive-complexity` and `[external.squawk]` as
   described under Phase 1 above, with the README, self-enable and records for them. Its
   criteria: the CI, worked-example and fixture, TypeScript parity, both squawk criteria, release and
   performance criteria above.
2. **Unused code** — the graph model change and the `unused` rule family under Phase 2 above.
   Its criteria: the CI, unused-code fixtures, knip parity, graph stability, adoption, release
   and performance criteria above.

## Open Questions

- None blocking. Resolved during work and recorded: the exact sonarjs handling of `??`, optional
  chaining and default parameters (parity decides it).
