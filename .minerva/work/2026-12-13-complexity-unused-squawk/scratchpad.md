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
- [reviewed — clean] divergence: sonarjs 4.2.2 scores per function (nesting reset, nested functions not rolled up), `&&`-only sequences, no recursion, JSX short-circuits free; call = replan (tier: reviewer floor). Skeptic confirmed against rule.js; noted: README must say `a || b || c` scores 0 and that `hotspots`' per-file model differs; anonymous-unit naming shifts on inserted callbacks (documented limitation)
- [reviewed — clean] new-plan acceptance: replan 2026-12-13 (sonarjs model for all three languages) (tier: reviewer floor). Noted, carried as work notes: two-sided fixtures stay; parity joins by start position with `max = 0`; module-level code belongs to no unit; edge kinds (`&&=`, comprehension contents, try/else, let-else, match guards) need fixtures or stated behaviour; module-level anonymous naming

## Work notes

- Performance baseline (before Phase 1): seekless HEAD a2e8ee25c as a scratch `git archive` copy with `.minerva/work/2026-11-29-tangle-conventions-engine/seekless/tangle.toml`, `tangle check --only graph,shape,declarative` with tangle main (c4a94b3) release build, Apple M-series 8 cores: 5.38 s cold, then 5.10 / 5.03 / 4.97 s. Baseline 5.0 s; Phase 1 budget 5.5 s, Phase 2 budget 6.0 s.
- squawk 2.75.0 pinned with `scripts/pin-tools.py` (release raw binaries, Linux = static musl, `checked = measured`; PyPI `squawk-cli` wheels as the fallback source, `checked = upstream`). Re-running the pinner also re-resolved checkov's requirements to newer patch versions; that drift is reverted and out of scope.
- squawk facts (read from its v2.75.0 source, not by running it): `--reporter json` prints an array of `{file, line, column, level, message, note, help, rule_name, column_end, line_end}`; exit 0 clean, 1 on violations or on an error (then no JSON). It walks up from the cwd for `.squawk.toml`, so tangle passes its own `--config`. 26 opt-in rules (`is_opt_in`) are included explicitly; `require-timeout-settings` is a deprecated alias of two default rules and is skipped. Inline directives: `-- squawk-ignore`, `-- squawk-ignore-file` and `-- squawk-disable-assume-in-transaction`.
- Cognitive-complexity edge decisions (from the replan review): module-level code is in no unit; an `&&` inside a comprehension or a default argument counts toward the enclosing unit; `&&=`/`||=`/`??=` never score; Python `try … else` +1 like `else`; Rust `let … else` +1 like `else`, match guards are not scored on their own (their `&&` chains are); a module-level anonymous function is `<module>/<anonymous #k>`.
- squawk on tryanllm's real migrations (`packages/db/migrations/0000_init.sql`, drizzle-kit generated; scratch copy, `assume-in-transaction = true`, `pg-version = "18"`), 5 findings, each with its disposition for tryanllm's strict-static-analysis unit:
  - `require-table-schema` ×2 (lines 1, 7): fix in tryanllm — declare the tables under a Drizzle `pgSchema` so generated SQL is schema-qualified.
  - `prefer-identity` (line 8, `bigserial`): fix in tryanllm — `bigint(...).generatedAlwaysAsIdentity()`.
  - `require-lock-timeout` and `require-statement-timeout` (line 15, the first `CREATE INDEX`): fix in tryanllm — drizzle-kit migrations are plain SQL meant to be reviewed; prepend `SET lock_timeout` / `SET statement_timeout` to each generated migration (a tangle declarative check can require the two lines in every migration file). An exemption citing a record is the fallback if that proves impractical.
- squawk end-to-end (`TANGLE_FETCH_TESTS=1 cargo test -p tangle-cli --test squawk`): bad migration → `squawk/adding-required-field` at line 3 and `suppression-uncited` for the bare `-- squawk-ignore` at line 1; a seed SQL file outside `paths` is neither linted nor a coverage gap; a migration written for a live database (timeouts set, schema-qualified, identity, text, timestamptz, `IF NOT EXISTS`) is clean; `[external.squawk]` without `assume-in-transaction` exits 2 naming the option. `tangle tools verify` reports `squawk 2.75.0 verified (release)`.
