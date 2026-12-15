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
- [reviewed — clean] completion verification: Verifier reproduced all 6 criteria (criterion 6's CI/tag parts post-merge) (tier: reviewer floor; code review dispatched alongside)
- [solo] review triage: 8 FIX / 0 SUGGEST / 0 IGNORE (tier: default-solo row — every finding had a writable failure scenario and was absorbable; none had two defensible dispositions; none a load-bearing divergence)
- [solo] whole-proposal restart check: not stale — approach pick unchanged, no phases, the approach fold did not rewrite Goal or Success criteria beyond the whole-proposal's own polish
- [solo] promote partition: 1 PROMOTE (decision: tangle format's file set and rustfmt-through-stdin) / 3 MERGE (implementation, review fixes, plugins module) / rest DISCARD / 0 TODO (tier: default-solo row — no entry had two defensible buckets; tangle's own 8 baselined format entries are pre-existing accepted debt, named in the final report, not a defect of this unit)

## Work notes
- Gap 1: `biome::CONTRADICTS_TSC` + `tsc: bool` into `biome::config`; `Ctx.tsc` set from the resolved config (not `--only`), and `sync_plan` passes the same, so the run config, synced `biome.jsonc` and `external-config` agree. biome.rs doc cites `.minerva/knowledge/2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag.md` — promote must write that exact filename.
- Regression test `tsc_and_biome_never_both_reject_an_index_signature_read` (native.rs) fails with the fix disabled (`if false && tsc`) and passes with it.
- Gap 2: `tangle_external::format` + `tangle_core::exempt::file_exemptions` + `Command::Format`. `lib.rs` hermetic env scrub extracted to `scrub()` and reused.
- rustfmt stdin `--emit stdout` prints the bare file and does not follow `mod foo;` (checked by hand; the rust test pins it: main.rs formatted, child.rs not).
- Dogfood: `tangle format` on tangle itself reformatted 8 JS/Python files — exactly the 8 `biome/format`/`ruff/format` entries in tangle's own `tangle-baseline.json`. Correct behaviour (check judges them; baselined). Reverted: tangle's own baseline cleanup is not this unit's. Documented "Baselines" bullet in README Formatting.
- Self-check (`tangle_checks_itself_clean`) caught: rustfmt in new files (fixed with `tangle format crates` — dogfood), `main.rs` hotspot (complexity×coupling 2093 > 2000) and `run` too_many_lines → CLI `format` moved to `crates/tangle-cli/src/format.rs`; `format::run` cognitive 17 → per-tool helpers; `#[must_use]` on `covers`; `assert_eq!` over `assert!(is_empty())` in tests.
- Baseline: `run()` went 160→159 lines (a redundant block removed; the new match arm added one) — `tangle baseline` rewrote only that one `clippy/too_many_lines` entry (diff checked: 2 lines).

## Review triage 2026-12-14
Code review (local-diff mode, fresh-context subagent) + inline minerva audit (no findings: spec fidelity holds; knowledge compliance — hermetic scrub and explicit file chunks kept). Verifier: accept (all 6 criteria).
1. FIX — a fetch/cargo/metadata error aborts after earlier tools wrote files, losing the report and skipping later tools: per-tool errors become failures; the run goes on.
2. FIX — `cargo fmt --check` parse error dropped when another file has a diff: stderr `error` lines become a failure.
3. FIX — `Editions::of` lets a shallower target of another package win: pick the deepest package first, then the deepest of its targets.
4. FIX — `file_exemptions` validity looser than `apply` (unknown rule names): share the known-rule check; unknown config rule is the same error check raises.
5. FIX — named `.rs` file under no Cargo package gets no note: note it.
6. FIX — README "Upgrading to 3.1" omits that useLiteralKeys exemptions become `suppression-unused`.
7. FIX — tests: exit-2 path, outside-root error, `check --only biome` in a tsc repo, sync wiring, line-scoped inline directive.
8. FIX — validation runs twice in `tangle format`: build the rule set once (it also yields the known-rule set for 4).
- Review FIXes applied: all 8 (see triage). Extra self-check fallout: CLI `format` calling `crate::rules` made a `tangle ↔ tangle::format` runtime cycle → rule plugins moved to `crates/tangle-cli/src/plugins.rs` (also cleared the main.rs hotspot, 2040 > 2000). `exempt::apply` shrank (128→116 lines, cognitive 22→18) → `tangle baseline` diff checked: only those two entries lowered. 273 tests pass with `TANGLE_FETCH_TESTS=1`.
