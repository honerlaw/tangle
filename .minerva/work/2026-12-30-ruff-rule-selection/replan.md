# Replans: ruff-rule-selection

## 2026-12-31 — the fetch test compares both ways, and import rows follow `only`

### Original plan
- Success criteria: the fetch test holds that, for an old name, "the groups tangle's message names are the groups of the rules Ruff enables".
- Approach 8: with an `only` in `tangle.toml`, import reports a rule `only` leaves off as already off; "a `select` row says every stable rule runs unless `only` narrows them".
- Approach 5: with `only` in force, a `noqa` that names codes, none of which is on, is not judged.

### What changed
- The Verifier found the test checked one direction only: every group of Ruff's is in the message, but an extra group in the message would pass. The criterion was right and the test fell short.
- Code review, reproduced with the binary: import applied "already off" to path-scoped rule-offs only. `lint.ignore = ["E501"]` and a `*` per-file-ignore told the user to fix findings of a rule that does not run, and `select = ["E"]` was "already so" when no E rule runs.
- Code review: a `# noqa: E501` inside a string hid a real `# noqa: F401` later on the line.
- Code review: `RUF100` still reports a `noqa` for a preview rule or one tangle itself leaves off (`COM812`), unless a prefix in `lint.external` happens to cover it, which depends on the selection.

### New plan
- The criterion stands. The test compares the two sets of groups for equality.
- Import: a `select` entry whose every rule `only` leaves off is "not carried" and says to add it to `only`. The same entry in `ignore` or `per-file-ignores` is "already so". An entry is a code or a group, by its current or an old name (`TCH`), resolved to the rules it stands for now. Everything else is unchanged; a `select` entry with a rule that is on keeps the "unless `only`…" row.
- `noqa`: a line is left alone only when every `noqa` on it names codes and none of them is on. The cost: `# noqa: E501  # noqa: F401`, where Ruff reads only the first, is judged.
- `lint.external` stays as planned (the stable rules `only` leaves off); the README and docs say a `noqa` naming only rules that are off (preview and unknown codes included) needs no reason, and claim the `RUF100` half only for stable rules `only` leaves off.
- Success criteria: the import criterion gains the `select` and `ignore` rows. No other criterion changes.
