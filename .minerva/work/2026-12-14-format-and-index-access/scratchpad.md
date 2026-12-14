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
