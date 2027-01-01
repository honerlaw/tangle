# Configuration

tangle reads an optional `tangle.toml` at the project root, or the file `--config` names.
Without one, every built-in rule runs at a strict default (`layers`, `banned-edges` and
`independence` wait for a declaration, `unresolved-import` for `--strict`), and the linters run on
what tangle detects.

An unknown top-level key, an unknown rule id, an unknown key in a `[rules.<id>]` section (even
for a rule turned `off`) and an invalid glob are all errors.

## Top level

| Key | Type | Meaning | Page |
|---|---|---|---|
| `exclude` | list of globs | Files left out of the whole run. Relative to the root. | below |
| `tests` | list of globs | Which files are tests. Tests are still analyzed, but importing a module from a test does not count toward its fan-in. | [Import-graph rules](rules/import-graph.md#coupling) |
| `records` | list of path prefixes | Where a permanent exemption's cited record must live. Default `[".minerva/"]`. | [Exemptions](exemptions.md) |
| `[rules.<id>]` | table | A built-in rule's settings, or a cited lower severity. | [Rules overview](rules/overview.md) |
| `[languages.<name>]` | table | Per-language settings, such as Python's source roots. | [Languages](languages.md) |
| `[[checks]]` | list of tables | Declarative checks. | [Declarative checks](rules/declarative-checks.md) |
| `[external.<tool>]` | table | A native or outside linter's facts. | [Native linters](linters/native.md), [Outside linters](linters/outside.md) |
| `[[exemptions]]` | list of tables | Permanent exemptions. | [Exemptions](exemptions.md) |
| `[baseline]` | table | How pending findings are held. | [Baselines](baselines.md) |

## `exclude`

```toml
exclude = ["crates/*/tests/fixtures/**"]   # globs relative to the root
```

Files matching `exclude` are dropped from tangle's file list. In a git work
tree that list starts from the files git shows (tracked, plus untracked files that are not
ignored); elsewhere tangle walks the tree and skips what a `.gitignore` or `.ignore`
excludes.

## `tests`

The default list is `**/tests/**`, `**/test/**`, `**/__tests__/**`, `**/*.test.*`,
`**/*.spec.*`, `**/test_*.py`, `**/*_test.py` and `**/conftest.py`. Setting `tests` replaces
it; `tests = []` counts every importer toward fan-in. The same list tells the
[unused-code rules](rules/unused-code.md#entries) which files are entries.

## `[rules.<id>]`

Every rule of the graph, unused, shape and a11y families takes a section, and every such section
takes `severity` and `reason`. The meta rules and the `external-*` rules take no section: naming one is an
unknown-rule error.

```toml
[rules.cycle-type-only]
severity = "warning"   # error | warning | note | off
reason = "the generated client imports types both ways (.minerva/knowledge/2026-01-05-decision-client-types.md)"
```

Every rule runs at `error` without configuration. A severity below it needs a `reason` that cites
a record, as an [exemption](exemptions.md) does. One that cites none is a `suppression-uncited` finding,
and the rule still runs at `error`. A `reason` without a lowered severity is a config error.
Thresholds, `paths` and `exclude` need no reason.

Each rule's own keys are on its page. A section replaces a rule's defaults key by key:

| Section | Keys | Page |
|---|---|---|
| `[rules.coupling]` | `max-fan-out`, `god-fan-in`, `god-fan-out` | [Import-graph rules](rules/import-graph.md#coupling) |
| `[rules.barrel-fan-out]` | `max` | [Import-graph rules](rules/import-graph.md#barrel-fan-out) |
| `[rules.hotspots]` | `max-score`, `min-complexity` | [Import-graph rules](rules/import-graph.md#hotspots) |
| `[rules.layers]` | `layers`, `allow-type-only` | [Import-graph rules](rules/import-graph.md#layers) |
| `[rules.banned-edges]` | `bans` | [Import bans](rules/import-bans.md) |
| `[rules.independence]` | `groups` | [Import bans](rules/import-bans.md#independence) |
| `[rules.one-export]` | `paths`, `exclude`, `max` | [File shape](rules/file-shape.md#one-export) |
| `[rules.file-length]` | `limits` | [File shape](rules/file-shape.md#file-length) |
| `[rules.copied-code]` | `paths`, `extensions`, `exclude`, `min-tokens`, `min-files` | [File shape](rules/file-shape.md#copied-code) |
| `[rules.cognitive-complexity]` | `paths`, `exclude`, `max` | [File shape](rules/file-shape.md#cognitive-complexity) |
| `[rules.a11y-pressable-role-or-label]`, `[rules.a11y-valid-role]`, `[rules.a11y-image-description]`, `[rules.a11y-text-input-label]` | `paths`, `exclude`, `components` (given on one, it applies to all four) | [React Native accessibility](rules/react-native-a11y.md) |
| `[rules.unused-file]` | `entries` | [Unused code](rules/unused-code.md) |
| `[rules.unused-export]` | `entries` | [Unused code](rules/unused-code.md) |
| `[rules.unused-dependency]` | none | [Unused code](rules/unused-code.md) |
| `[rules.undeclared-dependency]` | none | [Unused code](rules/unused-code.md) |

## `[languages.<name>]`

```toml
[languages.python]
roots = ["services/api/src", "libs/shared"]  # replaces the default source roots
```

## `[[checks]]`

Each entry is one declarative check with an `id`, a `kind` and a `message`. See
[Declarative checks](rules/declarative-checks.md).

## `[external.<tool>]`

One section per linter. tangle detects which linters to run, so a section supplies facts and may
replace what detection chose. `kubeconform` and `squawk` run only with a section.

```toml
[external.rustfmt.style]
max_width = 120

[external.actionlint]
runner-labels = ["ubuntu-8-core"]

[external.squawk]
assume-in-transaction = true
```

A detected linter is switched off with `enabled = false` and a `reason` that cites a
record. See [Native linters](linters/native.md#switching-a-detected-tool-off) and
[Outside linters](linters/outside.md#switching-one-off).

`[external.ruff] only` runs some of Ruff's rules, also with a cited `reason`. See
[Ruff, a group at a time](linters/native.md#ruff-a-group-at-a-time).

## `[[exemptions]]`

```toml
[[exemptions]]
rule = "file-length"
path = "services/api/src/db/models.py"   # a path or a glob
reason = "the ORM mirror of schema.ts stays one file (.minerva/knowledge/2026-01-03-decision-one-orm-mirror.md)"
```

Each entry takes `rule`, `path` and `reason`. See [Exemptions](exemptions.md).

## `[baseline]`

```toml
[baseline]
ratchet = "exact"                   # or "lenient"
ceiling = { "copied-code" = 1031 }  # must equal the rule's entry total; --lower lowers it in place
```

See [Baselines](baselines.md).

## A complete example

tangle's own `tangle.toml` is a working example: it runs every rule at its default,
sets one formatter fact and cites a record for each exemption.
[Read it in the repository](https://github.com/honerlaw/tangle/blob/main/tangle.toml).
