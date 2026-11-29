# Proposal: tangle-analyzer

**Date**: 2026-11-29
**Status**: Draft

## Goal

Build **tangle**: a Rust CLI + library that builds a module dependency graph for Rust, TypeScript and Python repositories using tree-sitter, and runs pluggable structural rules over it — cycles, coupling/hairballs, layer and banned-edge rules, and complexity × coupling hotspots. It emits SARIF, runs standalone or as a Qlty plugin, and follows Qlty plugin conventions so it stays upstreamable into the Qlty ecosystem.

## Why

The aim is one tool setup per repository instead of a dozen. Qlty already covers strict linting (via its 60+ linter plugins), formatting, and per-function complexity/duplication (its own tree-sitter "smells"). What no mature tool covers is **cross-language dependency/architecture analysis**: existing options are per-ecosystem (dependency-cruiser, madge, import-linter) or young single-purpose tools (untangle, loctree, code-graph-cli). tangle fills that gap and plugs into Qlty so the whole stack stays one `qlty check`.

## Approach

### Workspace layout

A single Cargo workspace; plugins are compiled into one binary behind traits (no runtime plugin loading):

- `tangle-core` — graph model, `Language` and `Rule` traits, re-export resolution, finding/fingerprint model, SARIF/text/JSON emitters, config (`tangle.toml`), baseline.
- `tangle-lang-rust`, `tangle-lang-typescript`, `tangle-lang-python` — one crate per language plugin.
- `tangle-rules` — the built-in rules.
- `tangle-cli` — thin CLI; binary name `tangle`. (The `tangle` crate name is taken on crates.io; `tangle-core`/`tangle-cli` are free. Distribution is GitHub releases, so this does not block anything.)

### Graph model

- `Module { id, path, language, package }` — a graph node. External dependencies are recorded on edges but are not nodes.
- `Edge { from, to, kind, sites }` where `kind ∈ { Runtime, Deferred, TypeOnly }` and `sites` are the source spans that produced it.

### `Language` trait

`detect` → `discover_modules` → `extract_imports` (embedded tree-sitter queries; each import classified Runtime / Deferred / TypeOnly) → `extract_exports` (per-module export table, including re-exports) → `resolve` (→ `Internal(ModuleId) | External(name) | Unresolved`).

**Re-export see-through is generic, in core:** a named import that lands on a module which merely re-exports the symbol is followed to the module that defines it (edge annotated "via <barrel>"); `export *` / glob re-exports are followed to their targets. Chains are followed to the defining module with cycle protection. This uniformly handles TS barrel `index.ts`, Python `__init__.py` re-exports, and Rust `pub use` facades.

### Language plugins

- **Rust** — `cargo metadata` for workspace crates + a walk of each crate's `mod` tree. One node per file; inline `mod {}` blocks (including `#[cfg(test)] mod tests`) fold into their file. `mod child;` declarations are containment, **not** dependency edges. Edges come from `use` items and `crate::` / `super::` / `self::` paths in code. Parent↔child mutual use **is** a cycle (strict); `pub use` re-exports are seen through. All `#[cfg]`-gated modules are included regardless of configuration. Known limitation: imports produced by macro expansion are invisible.
- **TypeScript** — parsed with `tree-sitter-typescript` (TS + TSX); resolved with the `oxc_resolver` crate (tsconfig `paths`/`baseUrl`, project references, pnpm/yarn/npm workspaces, package.json `exports`, index/barrel files). `import type`, `export type`, inline `type` specifiers and `typeof import(...)` → TypeOnly (verified: the grammar marks these with a `type` keyword node). Untagged imports whose bindings appear only as `type_identifier` in the file → TypeOnly. Dynamic `import()` → Deferred.
- **Python** — hand-written resolver: configurable source roots (default: repo root and `src/`), absolute and relative (`.`/`..`) imports, packages and `__init__.py`. Imports under `if TYPE_CHECKING:` → TypeOnly; function-local imports → Deferred.

### Rules (`Rule` trait: graph + config → `Vec<Finding>`)

All rules default to severity **error** (strict); `tangle.toml` can tune severity, thresholds and ignores.

- **Cycles** — strongly connected components (Tarjan) on three nested subgraphs; each cycle is classified by the weakest edge kind it needs: `cycle-runtime` (Runtime edges only), `cycle-deferred` (needs a Deferred edge), `cycle-type-only` (needs a TypeOnly edge). Each SCC is reported once with a representative shortest cycle path as related locations.
- **`coupling`** — fan-in, fan-out, instability, god-module detection; rolled up per package and per directory.
- **`layers` / `banned-edges`** — declared in `tangle.toml` (layer order, forbidden import patterns).
- **`barrel-fan-out`** — optional rule on barrels/re-export facades that fan out excessively.
- **`hotspots`** — tangle's own cheap per-file complexity score (branch/nesting count from the tree-sitter tree) × coupling. Per-function complexity reporting stays Qlty's job.

### Findings, output, CI

- `Finding { rule_id, severity, message, primary_location, related_locations, fingerprint }`. Fingerprints are stable across unrelated edits (built from rule id + sorted module identities, not line numbers).
- Outputs: SARIF 2.1.0 (primary), human text, JSON graph dump. Exit codes: 0 clean, 1 findings at error severity, 2 tool error.
- Unresolved imports are counted and reported as diagnostics; `--strict` promotes them to findings.
- Parsing is parallel (rayon).

### Baseline

`tangle baseline` writes `tangle-baseline.json` (fingerprints + per-finding metrics such as SCC size). `tangle check` fails only on findings that are new or worsened (e.g. a cycle that gained modules, a fan-out that rose past its baselined value) and reports fixed ones.

### Qlty integration

A plugin definition in `qlty/plugin.toml`, modeled on Qlty's own Checkov/Trivy plugins (verified in `qlty-config/src/config/plugin.rs`): `target = { type = "literal", path = "." }`, `batch = false`, `output_format = "sarif"`, `cache_results` left unset (defaults to `false`, so cross-file findings are never served from a stale per-file cache), binary installed via `[plugins.releases.tangle]` from GitHub releases. Repos consume it through a `[[source]]` entry.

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

- How Qlty filters findings from a literal-target plugin to changed files in `qlty check` (diff mode) — verify in phase 1; tangle's own baseline covers CI gating either way.
- Exact default thresholds for coupling, instability, god-module size and barrel fan-out — calibrated on the user's real repo in phase 3.
- Whether the shared Qlty `[[source]]` lives in this repository or a separate plugin-source repository.
