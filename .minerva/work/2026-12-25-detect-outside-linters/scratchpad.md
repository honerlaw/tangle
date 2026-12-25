# Scratchpad: detect-outside-linters

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-25
- [reviewed — folded] scope check: one unit, one PR; offline-suite criterion reworded, more tests, tools fetch/verify and coverage gate added (tier: reviewer — scrutiny: existing interface change; parallel wave)
- [rechecked — escalated] scope check: F1 failed build silent under --only (same item as approach F1) → one Adjudicator dispatch for both gates
- [adjudicated — escalated] scope check: F1 unresolved → user
- [escalated to user] scope check: same question as approach selection, asked once
- [reviewed — folded] approach selection: A (detect all, osv-scanner and trufflehog included) over B (those two opt-in) and C (guess facts); unbuildable kustomize, test plan, squawk record, disclosure folded (tier: reviewer — scrutiny: ambiguity, interface change; parallel wave)
- [rechecked — escalated] approach selection: F1 silent under --only, F2 partial render gives secondary findings → Adjudicator
- [adjudicated — escalated] approach selection: F1, F2 unresolved → user
- [escalated to user] approach selection: broken detected kustomization → user chose "Report and carry on": one error per folder, Kubernetes linters skipped for the run
- [reviewed — folded] whole-proposal (restart): first-wave review stale (a fold rewrote Success criteria), its points merged; restarted Skeptic found unjudged baselines/exemptions and planner errors; folded (tier: reviewer — scrutiny: interface change, blast radius; parallel wave restart)
- [rechecked — residual folded] whole-proposal: C3 partial; new F1 (one unreadable action.yml dropped all shellcheck work) judged not load-bearing, since the run still fails with a finding and is stricter than nothing today; planner now skips only the bad input; F2-F4 folded
