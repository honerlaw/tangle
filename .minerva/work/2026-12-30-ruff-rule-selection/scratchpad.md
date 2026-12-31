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
