# Scratchpad: tangle-analyzer

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-11-29

- [user-directed] scope check: one unit, 3 phases (core+Rust+cycles+Qlty / TS+Python / structural rules+baseline) — user approved per-section in interactive minerva:propose before this auto run started
- [user-directed] approach: A (tree-sitter + borrowed resolvers: oxc_resolver for TS, Cargo.toml/mod-tree for Rust, hand-written Python) over B (all hand-written) and C (native parsers) — user picked in interactive propose
- [user-directed] whole-proposal: approved section-by-section by the user after grill-plan
- [escalated to user] pre-flight in-flight collision: unit 2026-11-29-tangle-analyzer already Draft → user chose "resume that unit" (escalations: 1)
- [escalated to user] no GitHub remote for ship → user chose to create private repo honerlaw/tangle; created and pushed main (hardcoded ship-phase blocker surfaced pre-run, same interaction)
- [escalated to user] phase-1 completion: qlty CLI install blocked by auto-mode classifier → user chose to install qlty themselves (escalations: 2)
- [reviewed — clean] phase-1 completion verification: Verifier reproduced all 4 criteria + deliverables (tests, self-check exit 0, fixture 2 cycles, qlty smoke full + diff); noted non-blocking: plugin path in proposal text, CI/release untested until push/tag (tier: reviewer floor — Verifier)
- [solo] phase-1 review triage: 20 FIX (#1-13, #15-21 incl. #6 via the same binding-walk fix as #9) / 1 SUGGEST (#14b private repo blocks Qlty release download — user decision) / 0 IGNORE; no replan (all defects within the approved approach) (tier: default-solo row — no finding had two defensible dispositions)
- [solo] phase-1 Mode B promote partition: 3 PROMOTE (qlty diff-mode constraint, qlty plugin mechanics reference, Rust manifest decision); rest stays in scratchpad for the final Mode A pass (tier: default-solo row — each item had one dominant bucket)

- [solo] phase-2 config surface: generic `[languages.<name>]` tables in `tangle.toml`, deserialized by each plugin (`Config::language::<T>()`), instead of a typed `[python]` section in core (tier: solo — additive, reversible, no knowledge tension; keeps core language-agnostic per the plugin design)
- [solo] phase-2 TS: an untagged import whose name is never used counts as Runtime, not TypeOnly (tier: solo — conservative direction: may over-report a cycle, never hides one; `verbatimModuleSyntax` keeps such imports at runtime)
- [solo] phase-2 Python: no edges to parent packages' `__init__` for `import a.b.c` (tier: solo — the alternative puts every subpackage in a cycle with its parent; documented in README)
- [reviewed — pending Verifier] phase-2 "user's real TS/Python repo" = ~/Development/seekless (largest TS+Py repo found: 13.7k TS + 3.3k Py tracked files; doubles as the ~10k-file perf measurement); conditor-spark and plewtus run as extra smoke (tier: reviewer — interpretation of the user's words; the Verifier is asked to test it)
- [solo] phase-2 review triage: 8 confirmed + 3 plausible + 5 nits → FIX; KEEP #4 (Python sibling `__init__` edges — conflicts with user-chosen see-through; documented), top-level `await import()` Deferred (per proposal), 2 rare-syntax nits documented; no replan (tier: default-solo row — each KEEP preserves already-documented/approved semantics, every FIX is a defect inside the approved approach)
- [solo] phase-2 Mode B promote: 2 PROMOTE (build-state pattern, oxc_resolver reference); rest stays for the final Mode A pass (tier: default-solo row)
- [reviewed — Verifier: yes-with-caveats] phase-2 completion: criteria 1, 2 and unit-wide verified; caveat defects V1–V3 fixed in c25090c; seekless interpretation judged the most plausible reading (tier: reviewer floor — Verifier)
- [solo] phase-2 ship: phase resolution via `git branch --merged` reported phase 1 unmerged because #1 was squash-merged (a squash commit is not a descendant of the branch); progress re-derived from GitHub's merged-PR head refs (#1 `2026-11-29-tangle-analyzer` merged 17:15Z) → next_branch = phase-2, matching the checkout (tier: solo — observable fact, GitHub is ship's stated source of truth; plugin limitation noted for the final report)
- [solo] phase-3 rule API: `Rule::check` returns `anyhow::Result` so rules can reject bad `[rules.<id>]` options; `RuleConfig` flattens rule options (rules validate with `deny_unknown_fields`); `Finding` gains `metric` + `members` for baselines; `Module` gains `complexity` (tier: solo — internal API, no external consumers, every call site updated in-unit)
- [solo→Verifier] phase-3 rule semantics: coupling = distinct modules over all edge kinds; god module = fan-in ≥ 30 AND fan-out ≥ 20; hotspot = complexity × (fan-in + fan-out) gated by min-complexity (a trivial module imported everywhere — `database/client.ts`, complexity 4, fan-in 1137 — is not a hotspot); barrel fan-out = distinct targets reached through a module by see-through (tier: drafted solo, routed to the phase-3 Verifier because thresholds are a success criterion)
- [solo→Verifier] phase-3 calibration on seekless (16,889 modules): fan-out p99.9 = 27 → max 40 (4 findings); god 30/20 (3); barrel max 30 (1: `@seekless/common` index, 39); hotspot min-complexity 25 (≈p99) and max-score 2000 (7). 15 structural findings, each spot-checked as a genuine outlier (tier: as above)
- [solo] phase-3 baseline semantics: match by fingerprint; metric findings worsen when the metric rises; cycles (members) match by shared modules — SCCs are maximal, so overlap means the same cycle changed; baselined while only losing members, worsened once gaining one; an entry whose members sit inside a current finding is absorbed, not fixed (tier: solo — follows the proposal's "cycle that gained modules / fan-out that rose" wording directly)
- [solo] phase-3: fix the phase-2 defect found during calibration (tsconfig `extends` of an uninstalled package broke all resolution under it) in this unit rather than filing it — promote's small-defect rule (tier: default-solo row)
- [solo] phase-3: the seekless baseline is written to the session scratchpad, not committed into seekless (another repo; writing there was not asked for) (tier: solo — conservative, reversible)
- [solo] phase-3 review triage: all 11 code-review findings FIX (1 merged cycles accepted, 2 runtime→type-only fix failed CI, 3 typos silent for option-less/disabled rules, 4–5 fallback paths/baseUrl, 6 else-if quadratic, 7 cycle paths not normalized, 8 export-error fallback, 9 duplicate fingerprints, 10 absorbed-only-into-reported); #11 (`*` crosses `/`) documented instead — layer/ban globs keep the same semantics as `exclude` (tier: default-solo triage row)
- [reviewed — Verifier: yes-with-caveats on criteria 1, 3, 5; no on baseline semantics and ban enforcement] phase-3 completion: Verifier defects V1 (merged cycles), V5 (else-if), V7 (duplicates), V8 (config↔finding cycle) were already fixed from code review; V2 (bans/layers bypassed through barrels), V3 (new importer worsens a baselined hotspot/god module), V6 (rename reported as "grew") and caveat 2 (test files inflate fan-in: `upsert_job` god module = 29/32 test importers) FIXED; V4 documented. Each re-verified by repro on seekless / the copy (tier: reviewer floor — Verifier; one dispatch spent, fixes verified by the main model against the Verifier's own repros)
- [solo] phase-3: test files excluded from fan-in by default (`tests` globs, configurable) — a module imported mostly by its tests is not a god module (tier: solo — directly answers a Verifier finding, configurable, documented)
- [solo] phase-3: `shared/metrics.py` stays a hotspot (complexity 44 from module-level label-seeding loops × 206 production importers); the Verifier judged it low-actionability. Kept: the metric is doing what it says, and it is accepted by the baseline (tier: solo — triage of one finding)
- [solo] Mode A promote partition: PROMOTE 3 (baseline matching decision, structural thresholds + test fan-in decision, uninstalled-tsconfig bug); MERGE INTO PROPOSAL (Approach rewritten to shipped reality, Open Questions resolved, Status Shipped); DISCARD (dogfood anecdote; Qlty diff-mode note — already in the constraint entry + README; minerva squash-merge phase-progress limitation — plugin issue, goes to the final report, not project knowledge); TODO none — remaining limitations (Python parent `__init__`, `export import =`, sitecustomize roots, private-repo release downloads) are documented in README and are user decisions, not defects (tier: default-solo row)
## Work notes

- Rust plugin reads Cargo.toml directly instead of shelling out to `cargo metadata` (routine choice: no cargo needed where Qlty runs plugins; workspace/path/renamed deps resolved by package name). Proposal text says `cargo metadata` — promote should rewrite Approach.
  → promoted to .minerva/knowledge/2026-11-29-decision-rust-plugin-reads-manifests-directly.md
- Rust parsing walks the tree with a cursor instead of tree-sitter queries: inline-mod context and `#[path]` attrs (preceding sibling nodes) need parent/sibling state that queries don't give cheaply. Queries stay the plan for TS/Python.
- In Rust every module-level `use` binds a name visible to child modules (private imports are visible to descendants), so all module-level `use` items are treated as re-export bindings for see-through.
- Macro args are unparsed `token_tree`s; `a::b::c` token runs are recovered as speculative paths (edge only if they resolve to an internal module). Without it, `vec![tangle_lang_rust::RustLanguage]` dropped the CLI→plugin edge.
- Dogfood win: first self-run found a real runtime cycle config ↔ finding (Severity lived in finding). Moved Severity to model.
- Qlty facts (from qlty source, not docs): literal target + batch=false precedent = checkov/trivy; cache_results defaults false; plugin with no releases/runtime/downloads → NullTool (runs binary from PATH); sources glob `*/plugins/linters/*/plugin.toml` so `qlty/plugins/linters/tangle/plugin.toml` in this repo works as a source; `[[source]] directory = ...` exists for local sources; GitHub asset pick = first asset whose name contains OS+CPU among allowed content types → never upload `*.sha256` per-asset files.
  → promoted to .minerva/knowledge/2026-11-29-reference-qlty-plugin-mechanics.md
- BLOCKER: auto-mode classifier denied downloading + running the qlty release binary. Phase-1 criteria "qlty check surfaces a planted cycle" and "changed-file filtering verified" need qlty installed by the user; scripts/qlty-smoke.sh is ready (`--diff` covers the filtering question).
- Qlty smoke verified (qlty 0.674.0): `qlty check --all` surfaces the planted cycle as `tangle:cycle-runtime` (level error → Qlty "high"; Qlty reports column 1 of the line).
- Qlty diff-mode finding: with only src/lib.rs changed, `qlty check` reports nothing — Qlty filters issues to changed files by primary location. A cycle anchored on an unchanged file is hidden in diff mode. Documented in README; CI should use `--all` or tangle's own baseline (phase 3).
  → promoted to .minerva/knowledge/2026-11-29-constraint-qlty-diff-mode-hides-cross-file-findings.md
- Qlty does not pass the caller's PATH to NullTool plugins; the smoke test adds `[[plugins.definitions.tangle.environment]] PATH = ${env.PATH}` (clippy plugin precedent). The published plugin downloads its binary, so it doesn't need this.

### Phase 2 (TypeScript + Python)

- (→ promoted to .minerva/knowledge/2026-11-29-reference-oxc-resolver-usage.md) TS resolution: `oxc_resolver` 11 with `TsconfigDiscovery::Auto` + `resolve_file` (nearest tsconfig per file; `resolve()` ignores Auto). Workspace packages without node_modules: resolve the specifier *from inside the package* (`resolve_file(<pkg>/package.json, spec)`) so oxc's package self-reference applies its `exports`; else `./<subpath>` from the package dir. Build-output paths (`dist/`, `lib/`, …) map back to `src/` both when resolution succeeds into an ignored file and when a relative import names a missing build file.
- TS type-only inference: per-file usage scan — `type_identifier`, identifiers under type contexts (annotations, `typeof` queries, `ns.T`, the type side of `as`/`satisfies`) are type uses; anything else is a value use; re-exporting a local via `export { x }` is a value use. Name-based, not scope-aware (a shadowing local counts as a value use → errs toward Runtime).
- Python: deepest valid root names a file (`src/shop/a.py` → `shop.a`); lookup prefers the importer's own root, then any (so `tests/` resolves into `src/`). `from pkg import name` → submodule `pkg.name` if it exists, else `pkg` with symbol `name` (see-through applies).
- Real-repo run, seekless @ ff6fbd9cb: 16,889 modules (13,628 TS / 3,261 Py), 55,816 edges, release build **1.5 s** wall (6.2 s CPU). 52 findings, all triaged REAL: 2 runtime (index-management ↔ recreate-index re-export loop; pipeline config ↔ get_config, which the source comments as a known circular import worked around by statement order), 1 deferred (load_config's function-local import dodging the same cycle), 49 type-only (consumer defines a type its dependency imports back with `import type` / `TYPE_CHECKING` — every type-only edge on a reported cycle is explicitly tagged; 0 inferred). 1 unresolved (`await import("../dist/…")` of a build artifact) was a FALSE POSITIVE → fixed by the missing-build-path mapping; now 0 unresolved. Externals spot-checked: no `@seekless/*` leaked as external; `typescript-api` is an `npm:` alias (correct). CORRECTION (Verifier): `@/assets` (a PNG through a tsconfig alias) was listed as external — fixed (assets resolved inside the project are ignored).
- Extra smoke: conditor-spark 618 modules / 9 Rust cycles (phase-1 strict parent↔child semantics) / 1 unresolved that is a genuinely broken path; plewtus 149 modules, clean.
- Qlty smoke extended: TS and Python planted cycles surface alongside Rust (`file_types` now rust/typescript/tsx/javascript/jsx/python — all six names exist in qlty 0.674.0's defaults).

## Review triage 2026-11-29

Local-diff mode (fresh-context subagent reviewer; no PR yet). Findings numbered as in the reviewer's report.
- FIX: 1 missing/excluded mod file → imports resolve to crate root (false cycle); 2 symlinks skipped; 3 dep `[lib] name` + workspace renames; 4 comment between attribute and item drops `#[path]`; 5 path prefix (turbofish/qualified) not visited; 6 module-alias re-export loses see-through; 7 `#[path]` on inline mod; 8 explicit [[test]]/[[example]]/[[bench]]; 9 imported name as path root → External; 10 non-UTF8 aborts; 11 SARIF columns bytes vs UTF-16, URIs unencoded; 12 deferred/type-only message may show runtime-only path; 13 macos-13 runner retired; 14a glibc → musl; 15-18 tests; 19 serial parse + O(n²) scan; 20 unknown rule ids silent; 21 dead workspace metadata, rust-version 1.85 wrong (let-chains need 1.88).
- SUGGEST: 14b repo is private → Qlty's unauthenticated release download and `[[source]] repository` won't work for others until it's public (user decision; in final report).

## Review triage 2026-11-29 (phase 2)

Local-diff mode (fresh-context subagent reviewer). Numbered as in the reviewer's report.
- FIX: 1a workspace package exports/main → missing dist (unbuilt) unresolved; 1b dist/types + dist/esm layouts dropped silently, bare workspace spec falls to Ignore; 2a `.d.ts` preferred over sibling `.js` (hides runtime cycle); 2b/8 edges from `.d.ts`/`.pyi` classified runtime; 3 verbatimModuleSyntax / preserveValueImports / importsNotUsedAsValues=preserve / emitDecoratorMetadata ignored (runtime imports inferred type-only — hides NestJS-style cycles); 5 PEP 420 namespace packages unresolved; 6 duplicate package.json names resolved non-deterministically (HashMap); 7 `export type *` runtime; (b1) unbounded recursion → stack overflow on deep trees; (b2) top-level IIFE require deferred; (b3) `if __name__ == "__main__"` imports runtime; nits: local `export { x as y }` alias not defined + glob following for `default`, only first alias binds, top-level-module relative import resolves, `env/` package skipped, out-of-root symlinked relative import → External(".").
- KEEP (documented, not changed): 4 Python sibling-package `__init__` execution not modelled — adding implicit ancestor-`__init__` edges would reintroduce the barrel edges the user chose to see through; README states the limitation. Top-level `await import()` stays Deferred (proposal: dynamic import → Deferred). `export import Z = require(...)` and re-exporting a value named `type`: rare syntax, listed as limitations.

### Phase-2 review fixes — applied

- All FIX items landed with regression fixtures `ts-edge-cases` / `py-edge-cases` (+ extractor unit tests, deep-nesting tests). Verifier defects V1 (`@/assets` external), V2 (`lib/` drop-mapping turned a broken import into a false edge — mapping now applies only to build dirs holding no project files), V3 (= reviewer 2a) fixed too.
- Fixing 1b exposed a FALSE NEGATIVE in the original seekless run (→ promoted to .minerva/knowledge/2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state.md): `@seekless/contract` (`exports` → `dist/index.*`, compiled from `gen/js` by its tsconfig) resolved into the gitignored `dist/` and was silently dropped (3,072 imports, no edge, no diagnostic). The first fix surfaced them as unresolved; mapping compiled output back through tsconfig `outDir`/`rootDir` resolves them: seekless now 57,763 edges (+1,950 into contract), 0 unresolved, the same 52 findings (fingerprint-identical), 1.6 s.
- `_eval_calls` (pipeline evals put on sys.path by sitecustomize.py) stays external by default: runtime path edits are not inferable; README points at `[languages.python] roots`.
- Analysis threads get 256 MiB stacks (virtual) — deep generated expressions (50k-term) no longer abort the run.

### Phase 3 — structural rules + baseline

- Rules: `coupling` (fan-out, god module), `barrel-fan-out`, `hotspots` in `tangle-rules/src/structure.rs`; `layers`, `banned-edges` in `layers.rs`; metrics (module / directory / package roll-ups) in `metrics.rs`, exposed as `tangle metrics`. Per-file complexity lives in `tangle-core/src/complexity.rs`, each language plugin supplies its branch node kinds.
- Baseline: `tangle-core/src/baseline.rs`; CLI `tangle baseline`, `check --baseline/--no-baseline`, auto-detects `<root>/tangle-baseline.json`.
- seekless (real tree): 67 findings (52 cycles + 15 structural), baseline written to scratchpad `seekless-baseline.json`; `check` with it exits 0. Warm runs 2.0–2.9 s (one cold-cache run 22 s, `user` 8.8 s — I/O, not CPU).
- Planted regression on a `git archive HEAD` copy of seekless (no node_modules): baseline → exit 0; planted Python runtime cycle `_config_state` ↔ `_llm_client_kwargs` → exit 1, reporting the new runtime cycle and the deferred component it grew.
- **Found while doing that:** the uninstalled copy had 21,423 unresolved imports and 5k fewer edges. Cause: root/frontend tsconfig `extends: "expo/tsconfig.base"` (not installed) → oxc returns `TsconfigNotFound` for every resolution under it. Fixed: retry without tsconfig discovery, applying that tsconfig's `paths`/`baseUrl` as read by tangle. Copy graph is now identical to the installed tree (diff = the 2 planted edges). Fixture `ts-uninstalled`.
- Baseline "fixed" miscount: a type-only SCC absorbed into a grown deferred SCC was counted as fixed — fixed (absorbed entries are present).

### Phase-3 review triage (code review)

| # | Finding | Disposition |
|---|---|---|
| 1 | two baselined cycles fused → accepted | FIX — >1 overlapping entry = worsened ("merges N cycles") |
| 2 | runtime → type-only (a fix) reported as new | FIX — cycle kinds ranked; an entry of equal/stronger kind covers the finding |
| 3 | unknown keys silent for option-less / disabled rules | FIX — `RuleInfo::options`; `Config::validate` checks keys for every configured rule |
| 4 | inherited `paths` not rebased on child `baseUrl` | FIX — paths resolved after the extends chain merges |
| 5 | `baseUrl` alone ignored by fallback | FIX — bare specs tried under `baseUrl` |
| 6 | else-if chains score quadratically | FIX — `else if` / `elif` stay at their `if`'s level |
| 7 | cycle members/fingerprints not `/`-normalized | FIX |
| 8 | fallback misses `PackagePathNotExported` | FIX (Json kept: harmless) |
| 9 | duplicate fingerprints collapse | FIX — `count` per entry |
| 10 | absorbed-not-fixed over-broad | FIX — only reported findings absorb |
| 11 | `*` crosses `/` in layer globs | DOCUMENT — consistent with `exclude` |

Dogfood note: adding `RuleInfo` to `Config::validate` created a `config ↔ finding` runtime cycle; tangle's self-check test caught it.

### Phase-3 Verifier triage

| # | Defect | Disposition |
|---|---|---|
| V1 | merged baselined cycles accepted | already fixed (review #1) |
| V2 | bans/layers bypassed through re-export barrels | FIX — `via` modules are import targets for bans/layers |
| V3 | any new importer "worsens" a hotspot/god module | FIX — finding metric = own contribution (fan-out / re-exports / complexity) |
| V4 | `*` crosses `/` | documented (review #11) |
| V5 | else-if quadratic | already fixed (review #6); baselines regenerated |
| V6 | rename reported as "grew" | FIX — worsened only when the cycle gets bigger |
| V7 | duplicate unresolved accepted | already fixed (review #9) |
| V8 | uncommitted config↔finding cycle | already fixed |
| caveat | test importers inflate fan-in | FIX — `tests` globs, default test layouts |

Recalibrated on seekless after the fixes: 12 structural findings (6 coupling, 4 hotspots, 1 barrel — the `upsert_job` god module and the test-inflated `finalize` / `sources` / `eightfold` hotspots are gone); fan-in p99.9 108 (was 155); thresholds unchanged. Baseline 63 findings → `check` exit 0, 1.5 s warm. Copy: unchanged exit 0, planted cycle exit 1, a new test importing the `metrics.py` hotspot exit 0.
