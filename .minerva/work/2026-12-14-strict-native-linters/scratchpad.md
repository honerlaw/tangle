# Scratchpad: strict-native-linters

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-14
- [reviewed — folded] scope check: one unit, three phases (Ruff/ty/Biome owned → strict tsc/clippy/rustfmt → detection); folded per-phase performance and adoption criteria, tangle's own Python/JS self-adoption in Phase 3, "Upgrading" shipping in Phase 1 (tier: reviewer — not provably small; parallel wave)
- [rechecked — clean] scope check: fold-audit found C1–C4 addressed; its new concerns (Phase 1 size, external-config for tools not enabled, Phase 3 performance) not load-bearing and folded into the merged draft
- [reviewed — folded] approach: A (tangle-owned hermetic configs) became A + `tangle sync` + `external-config` drift/migration finding; thresholds tangle-fixed with per-tool fact allowlists; each phase a major release with BREAKING CHANGE footer; adoption mapping criterion; stable cache dir and pool plan; Goal narrowed for tsc/clippy. Rejected: B (overlay on repo configs — two config surfaces), C (committed generated configs as the run input — runs read repo files) (tier: reviewer — scrutiny: existing interface change on [external.ruff|ty|biome], ambiguity A vs C on editor parity, knowledge tension with the squawk fact/knob entry; parallel wave)
- [rechecked — escalated] approach: C4 partially (no skew check — residual not load-bearing, folded as an external-config dependency-version check); new concerns F2 (synced configs lack tangle's file scope) and F4 (exemptions only a post-filter, so editors show suppressed findings) load-bearing → Adjudicator; F1 (ty .venv) predates the revision, F3/F5/F6 not load-bearing and folded
- [adjudicated — escalated] approach: F2 and F4 unresolved — the revised decision does not say what the synced configs contain → user
- [escalated to user] approach: should synced configs carry tangle's exclude scope and [[exemptions]]? — user chose "carry both" (escalation 1 of 3)
- [reviewed — folded] whole-proposal (restart): first-wave review discarded as stale (the approach fold rewrote Goal and Success criteria); re-dispatched on the merged draft. Folded C1/C2 (compiled exemptions would make every exemption suppression-unused and bypass the citation rule → run config carries scope only, synced config adds only valid exemptions), C3–C9 (synced form defines drift, Biome nested-config measured first, per-phase criteria scoping, ty environment rule and criterion, Model scope wording, Phase 3 performance comparison, glob translation test) (tier: reviewer; parallel wave restart)
- [rechecked — residual folded] whole-proposal: C6 partially — residual (pool decision outcome, Poetry/requirements.txt declarations) not load-bearing, folded; new low concerns (glob forms, when an inexpressible glob errors) folded
