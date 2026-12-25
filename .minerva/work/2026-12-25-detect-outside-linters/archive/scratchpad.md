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
- [reviewed — folded] completion verification: Verifier reproduced all 13 criteria, and named two gaps against the Approach (one unreadable workflow dropped every checkov job; BOM and flow-form action.yml not recognised); both also in the code review, fixed as FIX items, no criterion changed so no replan (tier: reviewer floor)
- [solo] review triage: 6 FIX, 0 SUGGEST, 0 IGNORE; each finding was reproduced with a writable failure scenario, so no disposition was in doubt
- [solo] partition: 1 PROMOTE (decision), 1 MERGE (baseline: the larger entry wins, not the old one), rest DISCARD, 0 TODO

## Review triage 2026-12-25
1. FIX has_runs missed a BOM, non-UTF-8 and flow-form action.yml: parse first, then scan lines
2. FIX an exempted failure froze the tool's baseline entries: the larger of the old and new entry is kept
3. FIX exempting one broken kustomization hid that no cluster linter ran: the summary says what was not fully checked, and the message no longer offers it as an equal way out
4. FIX one unreadable workflow dropped every checkov framework: noted per file
5. FIX Dockerfile.md and DockerfileParser.java were read as Dockerfiles
6. FIX an uncited exemption under an unjudged prefix was not reported
