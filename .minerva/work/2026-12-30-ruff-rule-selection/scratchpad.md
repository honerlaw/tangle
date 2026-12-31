# Scratchpad: ruff-rule-selection

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-30
- [reviewed — folded] scope check: one unit, one PR, Ruff only; C1 import/decide.rs was a missed surface, C2 RUF100, C3 validate in resolve (tier: reviewer — new public config key; parallel wave)
- [rechecked — clean] scope check: C1–C3 addressed; add a unit assertion for lint.external prefixes and a criterion for only + enabled = false
- [reviewed — folded] approach: A, cited `only`; C1 RUF100 would flag and delete the noqa of rules `only` leaves off, so write lint.external; C2 only + enabled = false is an error; C3 knowledge entry amends 2026-12-03 (tier: reviewer — scrutiny: ambiguity, knowledge tension; parallel wave). Rejected: B uncited, C exemption globs, D ask the binary
- [rechecked — clean] approach: C1–C3 addressed; noted: lint.external also hides a mistyped code from RUF102
- [reviewed — folded] whole-proposal (restart): stale because folds changed Success criteria; C1 fetch-test criterion unsatisfiable, C2 rename table has no group names, so derive them (tier: reviewer — scrutiny: existing interface change, does not hold; parallel wave restart)
- [rechecked — clean] whole-proposal (restart): C1–C2 addressed; noted: name the single new code when an old group has only one
- [verified — revise] completion: 13 of 14 met; the fetch test compared an old name's groups one way only (tier: verifier — completion floor)
- [reviewed — folded] new-plan acceptance (replan 2026-12-31): C1 old group names in import rows, C2 RUF100 depends on the selection, C3 docs disagreed on which noqa needs no reason (tier: reviewer — floor)
- [rechecked — clean] new-plan acceptance (replan 2026-12-31): C1–C3 resolved, reproduced with the binary

## Review triage 2026-12-31
- FIX import: a pathless or `*` rule-off of a rule `only` leaves off gave advice to fix its findings
- FIX import: `select` of a group `only` leaves off was "already so"
- FIX docs: the RUF100 claim held only for stable rules `only` leaves off
- FIX directives.rs: a `noqa` in a string hid a real one later on the line
- FIX detect.rs, ruff.rs: out-of-date and overlong doc comments
- SUGGEST `# NOQA` in capitals and `# ruff: ignore[...]` are honoured by Ruff and not judged by tangle (existed before this diff)
- [verified — accept] completion, after the replan: 13 of 13 criteria reproduced (tier: verifier — completion floor)
- [solo] triage of the second code review: six low findings, all FIX (tier: solo — each local, one sensible disposition)

## Review triage 2026-12-31 (second pass)
- FIX named.rs: the `.flake8` row ignored `only`
- FIX decide.rs: the `select` row told the user to add an old name, which `only` refuses
- FIX importing.md, README.md: two sentences
- FIX detect.rs: a missing `reason` was described with the inline `permanent:` marker
- FIX ruff_rules.rs: one helper for what an old name is called now
- SUGGEST `# NOQA` and `# ruff: ignore[...]` → a standing fact in the knowledge entry
