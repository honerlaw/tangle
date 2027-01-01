# Exemptions

A finding that should stay for good gets a **permanent exemption** with a reason that cites a
record. An exemption is for a decision, not for work in progress: findings waiting to be fixed
belong in the [baseline](baselines.md).

## Two forms

Inline, in a comment on the finding's line or the line above it:

```ts
// tangle: allow banned-edges permanent: the migration shim imports the legacy client (.minerva/knowledge/2026-01-02-decision-legacy-shim.md)
import { client } from "../legacy/client";
```

In `tangle.toml`, for every finding of a rule in the files a path matches:

```toml
[[exemptions]]
rule = "file-length"
path = "services/api/src/db/models.py"   # a path or a glob
reason = "the ORM mirror of schema.ts stays one file (.minerva/knowledge/2026-01-03-decision-one-orm-mirror.md)"
```

## How an exemption works

- **Scope.** An inline `tangle: allow <rule>[, <rule>]` covers findings of those rules on its
  own line or the next. `tangle: allow-file <rule>` covers the whole file, for file-level
  rules such as `one-export`, whose finding points at the extra export. Either form counts
  only directly after a comment opener, outside a string.
- **Reason.** An inline exemption says `permanent:` before its reason. In either form the
  reason has at least three words, is not a placeholder (`todo`, `n/a`, `temporary` and the
  like), and names at least one existing file or directory under a `records` prefix.
- **Records.** `records = [".minerva/"]` by default, set at the top of `tangle.toml`. The
  cited path must exist, so an exemption cannot cite a record nobody wrote.

## The two findings about exemptions

| Rule | Finds | Effect |
|---|---|---|
| `suppression-uncited` | An exemption without `permanent:`, a reason of three or more words, or an existing record it cites | The exemption exempts nothing |
| `suppression-unused` | An exemption that exempts no finding | A stale exemption cannot hide the next violation |

Both always run, whatever `--only` selects, and judge only the rules that ran.

## Native directives

A native linter's own suppressions are held to the same rule when tangle runs that tool:

| Tool | Directives |
|---|---|
| ESLint | `eslint-disable`, `eslint-disable-line`, `eslint-disable-next-line` |
| oxlint | `oxlint-disable`, `oxlint-disable-line`, `oxlint-disable-next-line` |
| Biome | `biome-ignore`, `biome-ignore-all`, `biome-ignore-start`, `biome-ignore-end` |
| tsc | `@ts-expect-error`, `@ts-ignore`, `@ts-nocheck` |
| Ruff | `# noqa`, `# ruff: noqa`, `# flake8: noqa` |
| ty | `# type: ignore`, `# ty: ignore` |
| clippy | `#[allow(…)]`, `#[expect(…)]`, and their `#![…]` forms |
| rustfmt | `#[rustfmt::skip]`, `#![rustfmt::skip]` |

The rest of the line says `permanent:` and cites a record, or the directive is a
`suppression-uncited` finding:

```ts
// eslint-disable-next-line no-console -- permanent: the CLI prints its report (.minerva/knowledge/2026-01-04-decision-cli-output.md)
```

With [`only`](linters/native.md#ruff-a-group-at-a-time) in force, a `noqa` that names only rules that
are off is not judged until one of them is on.

The tool still honours the directive. A repository adopting tangle holds the directives it
already has in its baseline.

The outside linters' directives (`# shellcheck disable=`, `# hadolint ignore=`,
`checkov:skip=`, `-- squawk-ignore`) are held to the same citation rule. See
[Outside linters](linters/outside.md).

## Lowering a rule

A `[rules.<id>]` section's `severity = "off"`, `"warning"` or `"note"` needs a `reason` that cites
a record, in the same form as an `[[exemptions]]` entry's. Without one it is a
`suppression-uncited` finding and the rule runs at `error`. See
[Severity](rules/overview.md#severity).

## Switching a whole tool off

A detected linter is switched off the same way: `enabled = false` with a `reason` that cites
a record. See [Native linters](linters/native.md#switching-a-detected-tool-off) and
[Outside linters](linters/outside.md#switching-one-off).

## Running part of Ruff

`[external.ruff] only` needs a `reason` that cites a record too. See
[Ruff, a group at a time](linters/native.md#ruff-a-group-at-a-time).

## In editors

`tangle sync` writes each cited exemption into the owned tools' configs as the tool's own
per-path suppression, so an editor shows what `tangle check` reports. See
[Editors](editors.md).
