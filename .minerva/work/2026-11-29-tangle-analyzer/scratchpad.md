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

## Review triage 2026-11-29

Local-diff mode (fresh-context subagent reviewer; no PR yet). Findings numbered as in the reviewer's report.
- FIX: 1 missing/excluded mod file → imports resolve to crate root (false cycle); 2 symlinks skipped; 3 dep `[lib] name` + workspace renames; 4 comment between attribute and item drops `#[path]`; 5 path prefix (turbofish/qualified) not visited; 6 module-alias re-export loses see-through; 7 `#[path]` on inline mod; 8 explicit [[test]]/[[example]]/[[bench]]; 9 imported name as path root → External; 10 non-UTF8 aborts; 11 SARIF columns bytes vs UTF-16, URIs unencoded; 12 deferred/type-only message may show runtime-only path; 13 macos-13 runner retired; 14a glibc → musl; 15-18 tests; 19 serial parse + O(n²) scan; 20 unknown rule ids silent; 21 dead workspace metadata, rust-version 1.85 wrong (let-chains need 1.88).
- SUGGEST: 14b repo is private → Qlty's unauthenticated release download and `[[source]] repository` won't work for others until it's public (user decision; in final report).
