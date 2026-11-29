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

## Work notes

