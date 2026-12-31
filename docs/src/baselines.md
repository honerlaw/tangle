# Baselines

Findings waiting to be fixed are **pending**. `tangle baseline` writes them to
`tangle-baseline.json`, and `tangle check` then holds the findings to that file: it fails only
on what is new or worse.

A baseline is how a repository adopts tangle on an existing codebase without fixing everything
first, and without letting anything new in.

## What the file holds

One entry per finding identity (`rule`, `key`) with a `count`.

- The count is how many findings share the key, or for `copied-code` the copied tokens.
- An entry of a rule that measures something also keeps that metric: `coupling`,
  `barrel-fan-out`, `hotspots`, the cycle rules, `cognitive-complexity`, `one-export`,
  `independence` and indirect `banned-edges` chains.
- Keys do not use line numbers, so a baseline survives moved lines.
- An entry may carry a hand-written `"reason"`, kept through `--lower` and through
  `tangle baseline` rewrites.

`tangle check` uses the file when it exists at the project root, or the one `--baseline FILE`
names. `--no-baseline` reports everything.

## The exact ratchet

Under the default **exact** ratchet, every entry must equal what is measured. A check fails
on:

- **New** findings: an unlisted key, or more identical findings than the count.
- **Worsened** findings: a higher count or metric.
  - A cycle that grew, or fused two accepted cycles, is matched by its shared modules.
  - A fan-out that grew from 52 to 55 is reported with "worsened from 52 to 55".
  - Only the module's own contribution counts (fan-out for `coupling`, its re-exports for
    `barrel-fan-out`, its complexity for `hotspots`), so a new importer elsewhere does not
    fail CI.
- **Stale** entries: anything above what is measured, including a finding that is gone, a
  copy that shrank, or a cycle that lost a module. Each fails as a `baseline` finding until
  `tangle baseline --lower` writes it down, so the headroom cannot be spent on the next
  regression.

## Lowering

`tangle baseline --lower` only lowers or drops entries, re-keying a cycle that shrank. It
never adds or raises one, and it exits `1` while new or worsened findings remain.

Growth is a hand edit that review sees.

## Ceilings

With a ceiling, growth takes two edits: the entry and the ceiling.

```toml
[baseline]
ratchet = "exact"                   # or "lenient"
ceiling = { "copied-code" = 1031 }  # must equal the rule's entry total; --lower lowers it in place
```

A ceiling that differs from its rule's entry total is a `baseline` finding. `tangle baseline`
prints each rule's total, the number a ceiling takes.

## The lenient ratchet

The **lenient** ratchet fails only on new and worsened findings. Stale entries are counted as
fixed, and `tangle check` says how many. It suits a repository adopting tangle on a large
codebase.

## Cycles that change kind

- A cycle that weakened (runtime to type-only, say after an `import type` fix) is the same
  cycle.
- One that strengthened (type-only to runtime) is new.

## With `--only`

A run that selects some rules holds only those rules' entries. Entries of rules that did not
run are neither accepted nor reported stale.

## With Ruff's `only`

A rule that [`[external.ruff] only`](linters/native.md#ruff-a-group-at-a-time) leaves off measures
nothing, so its entries are stale. Turning it on again reports its findings as new.

## What a run could not check

When a detected outside linter, or a detected ESLint, cannot evaluate its input (a `<tool>/not-evaluated` or
`kustomize/build` finding), that linter's entries are neither stale nor dropped by `--lower`.
`tangle baseline` writes nothing and exits `2` until the finding is fixed or exempted. While it is
exempted, `tangle baseline` accepts new findings of that linter but never lowers its entries, and
`tangle check` does not call them stale.

## Formatting

`tangle format` formats baselined formatting findings too. Run `tangle baseline --lower`
afterwards to drop their entries.

## Older files

Version 1 baselines still load.
