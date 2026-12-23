# Scratchpad: mit-license

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-23
- [reviewed — folded] scope check: one unit, one PR; Skeptic accepted but C1 showed an unconditional `tar … LICENSE` breaks a tag dispatch of a pre-license tag (the workflow file runs against the old tag's tree) — tarball step made conditional on the file; also C4 local `main` was one release behind, so the branch is cut from fetched `origin/main`; C5 third-party notices reworded as a present gap (tier: reviewer — solo denied: a licence is a cross-cutting contract; scrutiny: high blast radius / irreversible, existing interface change; parallel wave)
- [rechecked — clean] scope check: fold-audit found C1–C5 addressed, no new concerns
- [reviewed — folded] approach: MIT only (rejected: Apache-2.0 only; dual MIT OR Apache-2.0 — both change the published SPDX id for a patent grant nobody asked for); Skeptic accepted but C1 the facts omitted that `cognitive/score.rs` reimplements sonarjs behaviour (upstream is SSAL v1 / LGPL-3.0-only) — recorded with a token comparison, reported to the user; C2 README must not imply LICENSE covers the whole binary; C4 commit subject and PR title both `fix:`. Author's change in the same fold: wheel ships `dist-info/LICENSE` with no `License-File` header (only defined from Metadata 2.4) (tier: reviewer — scrutiny: high blast radius / irreversible, existing interface change; parallel wave)
- [rechecked — clean] approach: fold-audit found C1–C4 addressed; its two low wording points adopted (comparison extended to `helpers/jsx.js` and `helpers/location.js`; README names crates, std and musl rather than "crates in Cargo.lock")
- [reviewed — clean] whole-proposal (restart): first-wave review discarded as stale because the scope fold rewrote success criterion 6; re-reviewed the merged draft, Skeptic accepted with four non-blocking refinements, all adopted as wording: `package.py` sits under an exact Ruff baseline (new code must add no finding), "vendors no third-party source" qualified by the whitepaper examples in `parity.tsx`, README says "published after v3.1.0", criterion 5 gained the missing-LICENSE error (tier: reviewer — scrutiny: high blast radius / irreversible, existing interface change; parallel wave restart)
