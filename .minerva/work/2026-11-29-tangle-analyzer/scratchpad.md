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

## Work notes

- Rust plugin reads Cargo.toml directly instead of shelling out to `cargo metadata` (routine choice: no cargo needed where Qlty runs plugins; workspace/path/renamed deps resolved by package name). Proposal text says `cargo metadata` — promote should rewrite Approach.
- Rust parsing walks the tree with a cursor instead of tree-sitter queries: inline-mod context and `#[path]` attrs (preceding sibling nodes) need parent/sibling state that queries don't give cheaply. Queries stay the plan for TS/Python.
- In Rust every module-level `use` binds a name visible to child modules (private imports are visible to descendants), so all module-level `use` items are treated as re-export bindings for see-through.
- Macro args are unparsed `token_tree`s; `a::b::c` token runs are recovered as speculative paths (edge only if they resolve to an internal module). Without it, `vec![tangle_lang_rust::RustLanguage]` dropped the CLI→plugin edge.
- Dogfood win: first self-run found a real runtime cycle config ↔ finding (Severity lived in finding). Moved Severity to model.
- Qlty facts (from qlty source, not docs): literal target + batch=false precedent = checkov/trivy; cache_results defaults false; plugin with no releases/runtime/downloads → NullTool (runs binary from PATH); sources glob `*/plugins/linters/*/plugin.toml` so `qlty/plugins/linters/tangle/plugin.toml` in this repo works as a source; `[[source]] directory = ...` exists for local sources; GitHub asset pick = first asset whose name contains OS+CPU among allowed content types → never upload `*.sha256` per-asset files.
- BLOCKER: auto-mode classifier denied downloading + running the qlty release binary. Phase-1 criteria "qlty check surfaces a planted cycle" and "changed-file filtering verified" need qlty installed by the user; scripts/qlty-smoke.sh is ready (`--diff` covers the filtering question).
- Qlty smoke verified (qlty 0.674.0): `qlty check --all` surfaces the planted cycle as `tangle:cycle-runtime` (level error → Qlty "high"; Qlty reports column 1 of the line).
- Qlty diff-mode finding: with only src/lib.rs changed, `qlty check` reports nothing — Qlty filters issues to changed files by primary location. A cycle anchored on an unchanged file is hidden in diff mode. Documented in README; CI should use `--all` or tangle's own baseline (phase 3). Candidate knowledge entry.
- Qlty does not pass the caller's PATH to NullTool plugins; the smoke test adds `[[plugins.definitions.tangle.environment]] PATH = ${env.PATH}` (clippy plugin precedent). The published plugin downloads its binary, so it doesn't need this.
