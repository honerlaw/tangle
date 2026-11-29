# Proposal: tangle-analyzer

**Date**: 2026-11-29
**Status**: Shipped (2026-11-29)

## Goal

Build **tangle**: a Rust CLI + library that builds a module dependency graph for Rust, TypeScript and Python repositories using tree-sitter, and runs pluggable structural rules over it — cycles, coupling/hairballs, layer and banned-edge rules, and complexity × coupling hotspots. It emits SARIF, runs standalone or as a Qlty plugin, and follows Qlty plugin conventions so it stays upstreamable into the Qlty ecosystem.

## Why

The aim is one tool setup per repository instead of a dozen. Qlty already covers strict linting (via its 60+ linter plugins), formatting, and per-function complexity/duplication (its own tree-sitter "smells"). What no mature tool covers is **cross-language dependency/architecture analysis**: existing options are per-ecosystem (dependency-cruiser, madge, import-linter) or young single-purpose tools (untangle, loctree, code-graph-cli). tangle fills that gap and plugs into Qlty so the whole stack stays one `qlty check`.

## Approach

*Rewritten at promote to describe what shipped (one PR per phase: #1 core + Rust + cycles + Qlty, #2 TypeScript + Python, then structural rules + baselines).*

### Workspace layout

One Cargo workspace; plugins are compiled into one binary behind traits (no runtime plugin loading):

- `tangle-core` — graph model, `Language` / `LanguageSession` and `Rule` traits, generic re-export see-through, per-file complexity scoring, finding/fingerprint model, baselines, SARIF/text/JSON emitters, `tangle.toml` config and project walking (`.gitignore`-aware, `exclude` and `tests` globs).
- `tangle-lang-rust`, `tangle-lang-typescript`, `tangle-lang-python` — one crate per language.
- `tangle-rules` — cycles, coupling/barrel/hotspot threshold rules, layers/banned-edges, unresolved imports, and the coupling metrics (`tangle metrics`).
- `tangle-cli` — binary `tangle`: `check`, `baseline`, `metrics`, `graph`, `rules`.

### Graph model

- `Module { id, path, name, language, package, complexity, test }`; `Edge { from, to, kind, sites, via }` with `kind ∈ { Runtime, Deferred, TypeOnly }`, `via` = re-export facades seen through. External packages are recorded per module, not as nodes; unresolved imports are diagnostics.
- A `Language` detects itself and opens a `LanguageSession` that lists modules, extracts `FileFacts` (imports with per-name bindings, defined names, complexity) in parallel (rayon, 256 MiB-stack threads so deeply nested generated code cannot abort a run), and resolves each import to `Internal | External | Unresolved | Ignore`.
- **Re-export see-through is generic, in core:** a named import landing on a module that only re-exports the name follows to the defining module (`Binding::Name` / `Binding::Glob`, cycle-protected, `default` never through `export *`). Handles TS barrels, Python `__init__.py` re-exports and Rust `pub use` facades uniformly.

### Language plugins

- **Rust** — reads `Cargo.toml` manifests directly (no `cargo metadata`; see knowledge), walks each crate's `mod` tree; one node per file; `mod` declarations are containment, not edges; `use` items and `crate::`/`super::`/`self::` paths are edges; parent↔child mutual use is a cycle; macro-generated imports are invisible.
- **TypeScript/JavaScript** — tree-sitter-typescript (TSX grammar for `.tsx`/JS); `oxc_resolver` with each file's nearest tsconfig, runtime-first (JS beats a sibling `.d.ts`). The graph does not depend on build or install state: workspace packages resolve without `node_modules`, build output maps back to source (tsconfig `outDir`→`rootDir`, else `dist|lib|…`→`src`), and a tsconfig oxc cannot load (an `extends` of an uninstalled package) falls back to tangle's own reading of its `paths`/`baseUrl`. Type-only: explicit `type` forms plus untagged imports used only as types, unless the tsconfig preserves them (`verbatimModuleSyntax`, `preserveValueImports`, `importsNotUsedAsValues`, `emitDecoratorMetadata` in decorated files); every `.d.ts` edge. Deferred: `import()` and function-local `require()` (not inside IIFEs).
- **Python** — hand-written resolver. Source roots: repo root, each `pyproject.toml`/`setup.*` dir and its `src/` (or `[languages.python] roots`). Absolute/relative imports (submodule first, then name in package), `__init__` re-exports, PEP 420 namespace packages, `.pyi` stubs; virtualenvs found by `pyvenv.cfg`. Type-only: `TYPE_CHECKING` and stubs; deferred: function-local and `__main__` imports. Parent-package `__init__` execution is deliberately not modelled.

### Rules

All default to **error**; `[rules.<id>]` sets `severity` and the rule's own keys (unknown keys are errors for every rule).

- **Cycles** — Tarjan SCCs on three nested subgraphs; classified by the weakest edge kind needed (`cycle-runtime` / `cycle-deferred` / `cycle-type-only`), each SCC reported once with its shortest cycle through the required edge kind.
- **`coupling`** — fan-out > 40, or god module (fan-in ≥ 30 and fan-out ≥ 20). Counts distinct modules over all edge kinds; fan-in excludes test-file importers (`tests` globs).
- **`barrel-fan-out`** — a facade through which importers reach > 30 modules.
- **`hotspots`** — file complexity ≥ 25 and complexity × (fan-in + fan-out) > 2000. Complexity: each branch node adds 1 + nesting; `else if`/`elif` chains stay flat.
- **`layers` / `banned-edges`** — declared in `tangle.toml`; re-export facades an import passes through count as imported, so barrels cannot launder a dependency.
- **`unresolved-import`** — opt-in (`--strict`).

Thresholds were calibrated on the user's TS + Python monorepo (16,889 modules), all above the 99.9th percentile; 12 structural findings there.

### Findings, output, CI

- `Finding { rule_id, severity, message, location, related, fingerprint, metric, members }`; fingerprints come from rule id + sorted `/`-normalized module paths, never line numbers.
- SARIF 2.1.0, text, JSON; exit 0 / 1 (error findings) / 2 (tool error). tangle checks itself in CI.

### Baseline

`tangle baseline` writes `tangle-baseline.json`; `check` auto-detects it (or `--baseline`, `--no-baseline`) and fails only on new or worsened findings, reporting fixed ones. Cycles match by fingerprint, else by shared modules (SCCs are maximal): accepted while they shrink, are renamed or weaken (runtime → type-only); worsened when they grow or fuse two accepted cycles; new when they strengthen. Structural findings worsen only by the module's own contribution (fan-out, re-exports, complexity), so a new importer elsewhere does not fail CI. Identical findings are accepted up to the baselined count.

### Qlty integration

`qlty/plugins/linters/tangle/plugin.toml`, modeled on Qlty's Checkov/Trivy plugins: literal `.` target, no batching, SARIF, result caching off, binary from GitHub releases. Consumed through `[[source]]` pointing at this repository. Diff-mode `qlty check` hides cross-file findings (see knowledge); gate CI on `qlty check --all` or `tangle check`.

### Non-goals

Cross-language edges (e.g. TS calling Python over HTTP), call-level/function-level graphs, macro expansion, runtime plugin loading.

## Success criteria

- `cargo test` passes for the workspace, with per-language fixture suites covering each case listed in the phases below.
- tangle runs against its own repository in this repo's CI (`tangle check` exits 0 or matches a committed baseline).
- `qlty check`, with the tangle plugin enabled via `[[source]]`, surfaces tangle findings on a sample repo with a planted cycle.
- On the user's real TypeScript + Python repository: tangle runs to completion, every finding is triaged as real or false positive, false positives are fixed or filed, and a baseline is generated.
- A planted regression (a new cycle) on top of a baseline makes `tangle check` exit 1; an unchanged repo with a baseline exits 0.
- Analysis of a ~10k-file repository completes in under 10 seconds on a developer laptop (measured on the user's repo or a comparable open-source repo).

## Phases

1. **Core + Rust + cycles + Qlty** — `tangle-core`, `tangle-lang-rust`, the three cycle rules, SARIF/text/JSON output, CLI, `qlty/plugin.toml`, GitHub release workflow. Success: Rust fixtures (workspace with `mod` tree, planted runtime cycle, `pub use` facade that must *not* produce a cycle, parent↔child cycle that *must*) pass; tangle checks itself in CI; `qlty check` surfaces a planted cycle on a sample repo; Qlty's changed-file filtering behavior for literal-target findings is verified and recorded.
2. **TypeScript + Python plugins** — `tangle-lang-typescript` (oxc_resolver), `tangle-lang-python`. Success: TS fixture (pnpm monorepo with `paths`, `exports` maps, barrels, type-only and dynamic imports) and Python fixture (`src/` layout, relative imports, `__init__.py` re-exports, `TYPE_CHECKING` and function-local imports) produce exactly the expected edges and cycle classifications; tangle runs on the user's real TS/Python repo and every finding is triaged.
3. **Structural rules + baseline** — `coupling`, `layers`, `banned-edges`, `barrel-fan-out`, `hotspots`, `tangle baseline`. Success: default thresholds calibrated on the user's real repo; baseline generated there; planted-regression test exits 1 and unchanged repo exits 0; the ~10k-file performance target is met.

## Open Questions

*All resolved:*

- Qlty diff-mode filtering of literal-target findings — verified in phase 1: findings whose primary location is not a changed file are dropped (knowledge: `2026-11-29-constraint-qlty-diff-mode-hides-cross-file-findings`).
- Default thresholds — calibrated on the user's repo in phase 3 (above).
- Where the Qlty `[[source]]` lives — this repository.
