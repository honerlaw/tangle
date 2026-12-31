# Proposal: ruff-rule-selection

**Date**: 2026-12-30
**Status**: Shipped (2026-12-31)
**Closes**: #24

## Goal
A repository can run Ruff with only the rule groups it names, `[external.ruff] only = ["F", "B", "ASYNC"]`, and widen the list over time, with `check`, `baseline` and `sync` agreeing and the run saying how much is off.

## Why
Ruff goes from off to nearly every rule in one step. On a 3,400-module repository that is 353,195 findings, a 33 MB baseline, or 305 `[[exemptions]]` entries for "not yet".

## Approach
1. **Key.** `only` is a non-empty list of Ruff selectors: a group (`F`, `PL`, `PLR`), a code prefix (`E5`) or one code (`F841`). Absent = every stable rule, as now. Each entry must select at least one rule tangle can run. Otherwise it is a config error (exit 2): unknown, preview, removed, or named only in tangle's `EXCLUDED` (the message gives the reason); `ALL` (leave `only` out instead); and every old name Ruff still redirects, a code (`TCH001`) or a group (`TCH`, `TRIO`, `R`, `U`, `IC`), whose message names what it is called today. The table in `import/renamed.rs` lists full codes only, so `ruff_rules.rs` derives the answer for a group: it takes the table's old codes the selector matches (letters equal, digits a prefix, as in item 3) and names the groups of their new codes (`TCH` matches `TCH001`…`TCH010`, all now `TC`). There is no second table, and `today()` and the import's use of it do not change. Findings, exemptions and baseline entries carry today's codes, so the config does too. `only = []` and a non-list are errors.
2. **Citation (the issue's first open question).** `only` needs `reason = "… (.minerva/…)"`, held to the same standard as `enabled = false`. This keeps the decision that turning rules off takes a cited record (`.minerva/knowledge/2026-12-25-decision-every-rule-runs-at-a-strict-default.md`). Uncited: one `suppression-uncited` finding on the section and every stable rule runs. A malformed `only` is an error whether or not it is cited. `reason` with neither `only` nor `enabled = false` stays a config error. `only` is validated in `detect::resolve`, before an uncited one is dropped. `only` together with `enabled = false` is a config error (one `reason` cannot serve both), so a section never yields two findings. The uncited finding has its own carrier beside `Resolved.disabled` and its own words ("`only` for ruff …: ruff still runs every rule"). All of this is for `ruff` alone; on another tool `only` stays an unknown key.
3. **The rule list.** Config is validated before Ruff is fetched, so the pinned release's stable codes are compiled in: `crates/tangle-external/catalog/ruff-rules.json` (`{version, codes}`), written by `scripts/pin-tools.py` from `ruff rule --all --output-format json` of the pinned version, like `biome-rules.json`. Matching: letters equal and digits a prefix, plus `PL` for `PLC/PLE/PLR/PLW`. Checked against `ruff check --show-settings` of 0.17.7 for all 1,520 candidate prefixes: where the two differ, Ruff is redirecting an old name (rejected here, item 1), selecting `ALL`, or dropping D203/D213 (which `ignore` already drops).
4. **One selection.** `ruff::config` writes `select = <only>` instead of `["ALL"]` in both the run config and the synced `ruff.toml`; `ignore` stays. `detect::resolve` is where the citation is judged. It is called again on an already-resolved config (`sync::config_problems` -> `sync_plan`), so a cited section keeps `only` and `reason` and `ruff::read` accepts both; an uncited one loses both keys.
5. **`noqa`.** With `only` in force, a Ruff directive that names codes (`# noqa: X, Y`, `# ruff: noqa: X`, `# flake8: noqa: X`), none of which is on, gives no `suppression-uncited`. Old codes are mapped through the rename table first. A bare `# noqa`, or one naming any rule that is on, is judged as today. When a line has several, every one of them must name only rules that are off, since the first may be text in a string. Without `only` nothing changes.
   Ruff's own `RUF100` (unused `noqa`) reports a code that is not enabled, so when `only` selects `RUF100` the written config also carries `lint.external`, naming the stable rules `only` leaves off, in both the run and the synced config. Ruff matches `external` entries as plain string prefixes (`"D"` also covers `DTZ001`), so each entry is the shortest prefix that no rule that is on starts with. A code that is on and unused is still reported.
6. **Baseline and exemptions.** No special case: a rule `only` leaves out behaves as a built-in rule at `severity = "off"`. Its baseline entries are stale (`tangle baseline --lower` drops them), so turning the group on later reports its findings as new; its `[[exemptions]]` entries are `suppression-unused`.
7. **Summary.** The check summary line gains `ruff: 97 of 811 rules on ([external.ruff] only)` when Ruff ran and `only` is in force (stderr for json/sarif, as now). New defaulted method on `tangle_core::Rule`, beside `unjudged`.
8. **Not covered by `only`:** syntax errors and `ruff format --check` always run (one `ruff/format` exemption over `**` turns formatting off, cited). `tangle import` does not write `only`: it never loosens; with an `only` already in `tangle.toml`, a rule or group it leaves off entirely, by its current or an old name, is "already so" in `ignore` and `per-file-ignores` (an exemption would be `suppression-unused`), and "not carried" in `select`, naming what to add to `only`. Any other `select` row says every stable rule runs unless `only` names some.
9. **ty and Biome** do not get it now (issue's second open question: Ruff first). `only` there stays an unknown-key error.
10. **Docs**: README and docs/src (native linters, configuration, exemptions, baselines, importing as needed) via docs-sync.

## Success criteria
- `only = ["F"]` with a cited reason: `tangle check` reports `ruff/F401` and not `ruff/D100`; `tangle sync` writes `select = ["F"]` and a following check has no `external-config` finding.
- Uncited `only`: one `suppression-uncited` finding, and `ruff/D100` is still reported.
- Unknown, preview, removed, renamed, excluded, empty and non-list values each exit 2 with a message naming the entry.
- After baselining under `["F"]`, adding `"D"` reports D findings as new and leaves the F entries accepted; `tangle baseline` then accepts them with the F entries unchanged.
- `# noqa: E501` is skipped with `only = ["F"]`; `# noqa`, `# noqa: F401` and `# noqa: E501, F401` are still judged.
- With `only = ["F", "RUF"]`, `# noqa: E501` gives no `ruff/RUF100` finding, and an unused `# noqa: F401` does.
- With `only = ["F"]` in `tangle.toml` and a `ruff.toml` ignoring `E501` and `F401` for one path, `tangle import` writes an exemption for `ruff/F401` and none for `ruff/E501`. A rule or group `only` leaves off, by its current or an old name, is "already so" in `ignore` and `per-file-ignores`, and "not carried" in `select`, which says to add it to `only`.
- An `only` that is both malformed and uncited is a config error.
- The summary line states how many rules are on, in text output and on stderr for json.
- A fetch test takes every textual prefix of every stable code. Each one tangle accepts enables in the pinned Ruff exactly the rules tangle computes, less D203/D213. Each one tangle rejects falls in one of three cases: Ruff rejects it or enables nothing; every rule Ruff enables for it is in `EXCLUDED` (`D203`, `D213`, `COM812`, `ISC001`); or it is an old name, and the groups tangle's message names are the groups of the rules Ruff enables.
- The fetch test also asks about the old groups `TCH`, `TRIO`, `TYP`, `PDV`, `R`, `U` and `IC`, which are not all prefixes of today's codes.
- A unit test holds that no `lint.external` entry is a prefix of a rule that is on, and that every stable rule left off is covered by one.
- `only` with `enabled = false` is a config error.
- With no `only`, the written Ruff config is byte-identical to today's.

## Open Questions
None.
