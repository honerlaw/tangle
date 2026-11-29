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

- TS resolution: `oxc_resolver` 11 with `TsconfigDiscovery::Auto` + `resolve_file` (nearest tsconfig per file; `resolve()` ignores Auto). Workspace packages without node_modules: resolve the specifier *from inside the package* (`resolve_file(<pkg>/package.json, spec)`) so oxc's package self-reference applies its `exports`; else `./<subpath>` from the package dir. Build-output paths (`dist/`, `lib/`, …) map back to `src/` both when resolution succeeds into an ignored file and when a relative import names a missing build file.
- TS type-only inference: per-file usage scan — `type_identifier`, identifiers under type contexts (annotations, `typeof` queries, `ns.T`, the type side of `as`/`satisfies`) are type uses; anything else is a value use; re-exporting a local via `export { x }` is a value use. Name-based, not scope-aware (a shadowing local counts as a value use → errs toward Runtime).
- Python: deepest valid root names a file (`src/shop/a.py` → `shop.a`); lookup prefers the importer's own root, then any (so `tests/` resolves into `src/`). `from pkg import name` → submodule `pkg.name` if it exists, else `pkg` with symbol `name` (see-through applies).
- Real-repo run, seekless @ ff6fbd9cb: 16,889 modules (13,628 TS / 3,261 Py), 55,816 edges, release build **1.5 s** wall (6.2 s CPU). 52 findings, all triaged REAL: 2 runtime (index-management ↔ recreate-index re-export loop; pipeline config ↔ get_config, which the source comments as a known circular import worked around by statement order), 1 deferred (load_config's function-local import dodging the same cycle), 49 type-only (consumer defines a type its dependency imports back with `import type` / `TYPE_CHECKING` — every type-only edge on a reported cycle is explicitly tagged; 0 inferred). 1 unresolved (`await import("../dist/…")` of a build artifact) was a FALSE POSITIVE → fixed by the missing-build-path mapping; now 0 unresolved. Externals spot-checked: no `@seekless/*` or `@/` alias leaked as external; `typescript-api` is an `npm:` alias (correct).
- Extra smoke: conditor-spark 618 modules / 9 Rust cycles (phase-1 strict parent↔child semantics) / 1 unresolved that is a genuinely broken path; plewtus 149 modules, clean.
- Qlty smoke extended: TS and Python planted cycles surface alongside Rust (`file_types` now rust/typescript/tsx/javascript/jsx/python — all six names exist in qlty 0.674.0's defaults).

## Review triage 2026-11-29

Local-diff mode (fresh-context subagent reviewer; no PR yet). Findings numbered as in the reviewer's report.
- FIX: 1 missing/excluded mod file → imports resolve to crate root (false cycle); 2 symlinks skipped; 3 dep `[lib] name` + workspace renames; 4 comment between attribute and item drops `#[path]`; 5 path prefix (turbofish/qualified) not visited; 6 module-alias re-export loses see-through; 7 `#[path]` on inline mod; 8 explicit [[test]]/[[example]]/[[bench]]; 9 imported name as path root → External; 10 non-UTF8 aborts; 11 SARIF columns bytes vs UTF-16, URIs unencoded; 12 deferred/type-only message may show runtime-only path; 13 macos-13 runner retired; 14a glibc → musl; 15-18 tests; 19 serial parse + O(n²) scan; 20 unknown rule ids silent; 21 dead workspace metadata, rust-version 1.85 wrong (let-chains need 1.88).
- SUGGEST: 14b repo is private → Qlty's unauthenticated release download and `[[source]] repository` won't work for others until it's public (user decision; in final report).
