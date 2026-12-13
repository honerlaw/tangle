# Scratchpad: complexity-unused-squawk

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-13
- [reviewed — clean] scope check: one unit, two phases (complexity + squawk, then unused code); rejected one PR and three units. Skeptic noted the tangle-core model change for Phase 2 and per-phase README/self-enable split, both folded via the approach and whole-proposal gates (tier: reviewer — new public rule surfaces; parallel wave)
- [reviewed — folded] approach: option A (native in tangle); rejected B (per-function scores in tangle-core's per-file pass) and C (knip as an outside tool). Folded: tangle-core export/binding model change with alias-aware matching, squawk-only coverage side effect, `assume-in-transaction` required, Python/Rust oracle caveat (tier: reviewer — scrutiny: knowledge tension, existing interface change; parallel wave)
- [rechecked — escalated] approach: C1 residual (alias/barrel fixtures) folded; F1 (new Edge data changes serialized graph output, untested) and F2 (unused-dependency reads node_modules) → Adjudicator
- [adjudicated — escalated] approach: F1 and F2 unresolved → user
- [escalated to user] approach: F1 → keep the new data `#[serde(skip)]` and add a byte-identical graph criterion; F2 → manifest-only dependency usage, never read node_modules
- [reviewed — folded] whole-proposal: unfalsifiable "or listed" parity escapes, missing high-complexity fixtures, no tryanllm adoption or real-migration squawk criteria, Phase 1 CI wording, raw-binary hash wording, metric mechanism and performance baseline; all folded (tier: reviewer — scrutiny: knowledge tension, existing interface change; parallel wave)
- [rechecked — escalated] whole-proposal: F1 (graph output stability has no criterion) → Adjudicator; low F2–F4 (same-name metric, required-option validation, performance baseline per phase) folded into the text
- [adjudicated — escalated] whole-proposal: F1 unresolved → user
- [escalated to user] whole-proposal: F1 → same answer as the approach gate (no serialization, byte-identical criterion)
- [escalated to user] run: 2 of 3 propose decisions reached the user, so propose-ship-auto stopped by rule; the owner chose to continue as a supervised run: proposal written, owner skims it, then build Phase 1 with the same review gates
