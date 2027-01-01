# Scratchpad: pnpm-two-document-lockfile

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-31
- [solo] scope check: one unit, one PR, both pnpm-lock readers (tier: solo predicate — one concern, two `docs.first()` calls found by grep, no interface change)
- [solo] approach: read every document (tier: solo predicate — enumerated every-document vs last-document; the first covers all the second does without relying on order; real pnpm 12.31.0 lockfile inspected)
- [solo] whole-proposal: sound, each criterion is a named test or a command (tier: solo predicate — bounded fix to documented behaviour, no knowledge conflict)
- [reviewed — clean] completion verification: Verifier reproduced all 5 criteria, tests fail with the fix reverted (tier: reviewer floor)
- [solo] review triage: 0 findings from the code review and the audit (tier: default-solo row)
- [solo] promote partition: 1 PROMOTE (bug entry), 0 TODO, rest discarded (tier: default-solo row — no ambiguous entry)

## Work notes 2026-12-31
- Both new tests failed before the fix ("does not lock typescript"; peers empty). After it: whole workspace passes, `tangle check .` 0 findings.
- Real repo installed by pnpm 12.31.0 (two documents): tsc runs and reports a planted TS2322.
- docs-sync: README.md and docs/src already say pnpm-lock.yaml is read; no page states anything the fix makes false. No docs change.
