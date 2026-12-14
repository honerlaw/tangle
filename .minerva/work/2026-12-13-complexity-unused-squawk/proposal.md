# Proposal: complexity-unused-squawk

**Date**: 2026-12-13
**Status**: Shipped (2026-12-13)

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

**`cognitive-complexity`** (new shape rule in `crates/tangle-shape/src/cognitive/`; family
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

**Graph model (`tangle-core`).** `Module` gains three `#[serde(skip)]` fields, so `tangle graph`
output, every existing rule's findings and every consumer's baseline stay byte-identical
(decided by the owner, 2026-12-13):
- `exports: Vec<ExportBinding>`: the module's own exports (name, type-only, span, `reached`,
  and `uses`, the exported types a function, class or variable signature names);
- `reexports`: `(name passed on, defining module, name there)`;
- `entry`.

Instead of a per-edge binding list, `analyze` marks each export `reached` while it follows
re-exports to the defining module (`follow` now returns the final symbol). A whole-module import
(`import * as ns`, `require`, `import()`) takes every name, and `export *` takes every name but
`default`. A side-effect import (`Import.side_effect`, `import './x'`) takes none, and
`Import.reexport` marks names a module only passes on. A used export's signature types are used
too, one level deep, as in knip. Entries come from a new `LanguageSession::entries`:
- TypeScript: every `package.json` target (`exports` with one-`*` patterns into source, `main`,
  `module`, `types`, `typings`, `bin`, mapped from `dist` back to source), the files `scripts`
  name, and `.d.ts` files;
- Python: `__main__.py`, `conftest.py`, `[project.scripts]`/`gui-scripts`/`entry-points` targets,
  and modules with a top-level `__main__` guard (`FileFacts.entry`);
- Rust: every module, since the plugin walks each target's `mod` tree.

**Rules** (`crates/tangle-rules/src/unused.rs`, family `unused`, each off until configured):
- **`unused-file`**: a TypeScript/JavaScript or Python module no entry reaches over any edge.
  Entries are the plugins' entries, tests and `entries` globs. Seen-through barrels (`Edge.via`)
  are loaded; a Python `__init__.py` is reached with its package; React Native platform variants
  (`x.web.tsx`, `.ios`, `.android`, `.native`) are reached with `x`. For Rust, a `.rs` file inside
  a `[package]` directory that is in no `mod` tree and is not the build script.
- **`unused-export`** (TypeScript/JavaScript): an export of a reached, non-entry module that is
  not `reached` and not public. An entry's re-exports, and their signature types, are public. A
  platform variant's exports are used through its base. Overloads and value/type merges are one
  export.
- **`unused-dependency`** / **`undeclared-dependency`** (npm, per nearest `package.json`). Read
  from manifests, package-directory JSON configs (lockfiles excluded) and the committed lockfile;
  `node_modules` is never read
  (`2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state`). A declared dependency is
  used when:
  - a reached module of the package imports it (`.tsx`/`.jsx` import the JSX runtime: `react` or
    tsconfig `jsxImportSource`);
  - a `scripts` command runs it (name, last segment, or the `COMMANDS` table). A root dependency
    also serves workspace scripts that do not declare it;
  - a JSON config or non-dependency `package.json` field names it (`dep` or `dep/…`);
  - it is `@types/x` and the package imports `x` or a tsconfig lists it in `types`;
  - it is a peer of a used dependency. Peers come from a workspace package's own manifest, or the
    nearest committed lockfile (npm resolved like Node, pnpm by importer version; optional peers
    count; peers of peers follow; replan "peer dependencies come from the committed lockfile").

  A workspace package's use of a name only the root declares counts for the root. A bare import
  declared by neither the package nor the root is undeclared, unless it is a Node built-in or a
  type-only import of a declared `@types/x`. A dependency implied only by a framework config key
  (Expo's `userInterfaceStyle` → `expo-system-ui`) is outside the model; consumers exempt it
  (replan "knip parity: dependency findings knip infers from a framework config key").
- Keys: path; file + export name; manifest + dependency. Anything kept on purpose is a cited
  exemption; there is no ignore list.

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
  the issue types `files`, `exports`, `types`, `dependencies`, `devDependencies` and `unlisted`
  (not `binaries`) is reported by tangle (knip ⊆ tangle), and every tangle finding knip does not
  report is a true positive (the file, export or dependency is really unused), otherwise tangle
  is fixed. The exception is a dependency finding for a package whose name tangle reads nowhere
  (no import, script, JSON config string, `types` entry or lockfile peer) and that a framework
  config key implies, proven by a knip run with that plugin off (raw outputs saved). Files, exports and types findings never qualify. Each
  exception is named in a replan, a new one needing its own; today only `expo-system-ui` (replan 2026-12-13, "knip parity:
  dependency findings knip infers from a framework config key").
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
