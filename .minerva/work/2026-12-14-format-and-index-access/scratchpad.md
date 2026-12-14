# Scratchpad: format-and-index-access

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-14
- [solo] pre-flight: no collision — all local units promoted, remote unit branches belong to merged units, no open PRs; peer messaging skipped (not authorized); open-issue match: no open issues
- [user-directed] scope check: one unit, one PR — the seed says "Ship both in one unit"
- [reviewed — clean] whole-proposal: Skeptic accepted; non-blocking polish applied (criterion 6 reworded to a pre-merge `feat:` check, "Upgrading to 3.1" README note, inline-directive case in 4e, repo-wide precision loss stated); minor (3.1.0) upheld — rule changes that fail repos shipped as minors in 0.3.0/0.4.0 (tier: reviewer — scrutiny: new public interface, possible existing-interface change; parallel wave)
- [reviewed — folded] approach: C (useLiteralKeys off when tsc runs) + `tangle format` subcommand; folded C1 — rustfmt edition from `cargo metadata` instead of hand-parsed TOML, plus stdin-header test; C2–C4 documentation folds (rejected alternative D named) (tier: reviewer — scrutiny: genuine ambiguity, new public interface; parallel wave). Rejected: A drop tsc flag, B always exclude, D per-file overrides; `check --fix`
- [rechecked — clean] approach: fold-audit addressed C1–C4; its new concern on per-target editions taken as an implementation refinement (target src_path dir first, package dir fallback); cargo-metadata failure = exit 2
- [solo] whole-proposal restart check: not stale — approach pick unchanged, no phases, the approach fold did not rewrite Goal or Success criteria beyond the whole-proposal's own polish

## Work notes
- Gap 1: `biome::CONTRADICTS_TSC` + `tsc: bool` into `biome::config`; `Ctx.tsc` set from the resolved config (not `--only`), and `sync_plan` passes the same, so the run config, synced `biome.jsonc` and `external-config` agree. biome.rs doc cites `.minerva/knowledge/2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag.md` — promote must write that exact filename.
- Regression test `tsc_and_biome_never_both_reject_an_index_signature_read` (native.rs) fails with the fix disabled (`if false && tsc`) and passes with it.
- Gap 2: `tangle_external::format` + `tangle_core::exempt::file_exemptions` + `Command::Format`. `lib.rs` hermetic env scrub extracted to `scrub()` and reused.
- rustfmt stdin `--emit stdout` prints the bare file and does not follow `mod foo;` (checked by hand; the rust test pins it: main.rs formatted, child.rs not).
- Dogfood: `tangle format` on tangle itself reformatted 8 JS/Python files — exactly the 8 `biome/format`/`ruff/format` entries in tangle's own `tangle-baseline.json`. Correct behaviour (check judges them; baselined). Reverted: tangle's own baseline cleanup is not this unit's. Documented "Baselines" bullet in README Formatting.
- Self-check (`tangle_checks_itself_clean`) caught: rustfmt in new files (fixed with `tangle format crates` — dogfood), `main.rs` hotspot (complexity×coupling 2093 > 2000) and `run` too_many_lines → CLI `format` moved to `crates/tangle-cli/src/format.rs`; `format::run` cognitive 17 → per-tool helpers; `#[must_use]` on `covers`; `assert_eq!` over `assert!(is_empty())` in tests.
- Baseline: `run()` went 160→159 lines (a redundant block removed; the new match arm added one) — `tangle baseline` rewrote only that one `clippy/too_many_lines` entry (diff checked: 2 lines).
