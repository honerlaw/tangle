# Pending findings are held by an exact ratchet: new, worsened and stale all fail

**Date**: 2026-12-01
**Type**: decision
**Theme**: baselines
**Summary**: Default exact baseline fails on entries above what is measured; --lower only lowers; ceilings make growth two edits
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Before this, the baseline failed only on new or worsened findings. A finding that shrank or went away left headroom behind, and a later regression could spend it unseen. Seekless's copied-code gate had already settled on failing a stale entry. Its allowlists for `file-length` and `one-export-per-file` check only that the file exists, and both had gone stale: on seekless 60b70948c, 4 of 25 file-length entries and 6 of 26 one-export entries no longer violated anything.

## Finding
- `tangle-baseline.json` v2 entries are `{rule, key, count}`. The count is how many findings share the key, or the sum of `Finding.quantity` (copied tokens for `copied-code`). Coupling, cycle and hotspot entries also keep their metric.
- `[baseline] ratchet = "exact"` is the default. A check fails on an unlisted key (new), on a higher count or metric (worsened), and on a lower count or metric or a missing finding (stale, reported as a `baseline` finding). The lenient ratchet keeps the old semantics for adopting on a large codebase.
- A cycle whose members changed without growing matches its old entry by overlap and is stale. `--lower` re-keys it, so an improvement never needs a hand edit that looks like growth.
- `tangle baseline --lower` only lowers, drops or re-keys entries. It never adds or raises one, and it exits 1 while new or worsened findings remain. It lowers `[baseline.ceiling]` values in place with toml_edit.
- `[baseline.ceiling]` per rule must equal its entries' total, so raising anything takes an edit in two files.
- Entries keep a hand-written `reason` through `--lower` and full rewrites.
- `file-length` findings carry no metric. With one, every edit of an over-limit file would move its exact entry.

## Implications
- Seekless adoption drops the stale allowlist entries instead of carrying them: the fresh baseline only holds what violates today.
- A rule that wants a quantity ratcheted sets `Finding.quantity`. One that only wants presence held leaves both quantity and metric unset.
- `--only` holds only the entries of rules that ran, so a partial run never reports the other rules' entries as stale.

## Related
- [[2026-11-29-decision-baseline-matching-for-cycles-and-metrics]] — the overlap matching both ratchets still use
- [[2026-11-30-pattern-ordered-fingerprint-keys-must-be-a-single-part]] — how keys are built
