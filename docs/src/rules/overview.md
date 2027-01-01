# Rules overview

Every finding carries a rule id. A built-in rule has a fixed id; a
[declarative check](declarative-checks.md) reports under the `id` you give it; a linter's
finding is `<tool>/<check>`, such as `eslint/no-console` or `ruff/F401`.

## Built-in rules

| Rule | Family | Default | Finds |
|---|---|---|---|
| `cycle-runtime` | graph | error | Modules that import each other at runtime |
| `cycle-deferred` | graph | error | A cycle that only exists through a lazy or dynamic import |
| `cycle-type-only` | graph | error | A cycle that only exists through type-only imports |
| `coupling` | graph | error | A module importing too many modules, or a god module with high fan-in and fan-out |
| `barrel-fan-out` | graph | error | A re-export facade through which importers reach too many modules |
| `hotspots` | graph | error | A complex file that is also highly coupled |
| `layers` | graph | error, once layers are declared | An import from a lower layer into a higher one |
| `banned-edges` | graph | error, once bans are declared | An import, or a chain of imports, matching a declared ban |
| `independence` | graph | error, once groups are declared | A chain of imports between two members of an independence group |
| `unresolved-import` | graph | error, under `--strict` or when `--only` names it | An import tangle could not resolve |
| `one-export` | shape | error | A file exporting more functions than `max` (1) |
| `file-length` | shape | error | A file longer than its limit (200 lines of code) |
| `copied-code` | shape | error | 100 or more copied tokens between two files, or inside one |
| `cognitive-complexity` | shape | error | A function whose cognitive complexity exceeds `max` (15) |
| `a11y-pressable-role-or-label` | a11y | error | A React Native pressable with neither a role nor a label |
| `a11y-valid-role` | a11y | error | An `accessibilityRole` or `role` React Native does not accept |
| `a11y-image-description` | a11y | error | A React Native image with neither a description nor a decorative mark |
| `a11y-text-input-label` | a11y | error | A React Native text input with no label |
| `unused-file` | unused | error | A source file no entry reaches through imports |
| `unused-export` | unused | error | A TypeScript/JavaScript export no import in the project uses |
| `unused-dependency` | unused | error | An npm dependency nothing imports, runs or configures |
| `undeclared-dependency` | unused | error | An npm package imported without being declared |
| `external-config` | external | error | A lint config file, or a repository install of a tool tangle owns, that disagrees with what tangle runs |
| `external-coverage` | external | error | A file a linter should cover that reaches no enabled tool |
| `kustomize/build` | external | error | A detected kustomization that does not build, so the Kubernetes linters did not run |
| `suppression-uncited` | meta | error | An exemption, a severity below `error`, a tool switched off, or Ruff's `only`, without a reason that cites an existing record |
| `suppression-unused` | meta | error | An exemption that exempts no finding |
| `baseline` | meta | error | A baseline entry above what is measured, or a ceiling that differs from its entries' total |

`tangle rules` prints these with their default severities, except `external-config`,
`external-coverage` and `kustomize/build`, which exist only once a project's linters are assembled.

Where each is explained:

- graph: [Import-graph rules](import-graph.md) and [Import bans](import-bans.md);
- shape: [File shape](file-shape.md);
- unused: [Unused code](unused-code.md);
- a11y: [React Native accessibility](react-native-a11y.md);
- `kustomize/build`: [Outside linters](../linters/outside.md#kustomize);
- `external-config` and `external-coverage`: [Native linters](../linters/native.md) and
  [Outside linters](../linters/outside.md);
- `suppression-uncited` and `suppression-unused`: [Exemptions](../exemptions.md);
- `baseline`: [Baselines](../baselines.md).

## Families

`tangle check --only` takes a family name in place of rule ids:

| Family | Rules |
|---|---|
| `graph` | The import-graph rules |
| `unused` | `unused-file`, `unused-export`, `unused-dependency`, `undeclared-dependency` |
| `shape` | `one-export`, `file-length`, `copied-code`, `cognitive-complexity` |
| `a11y` | `a11y-pressable-role-or-label`, `a11y-valid-role`, `a11y-image-description`, `a11y-text-input-label` |
| `declarative` | Every `[[checks]]` entry |
| `external` | Every native and outside linter, with `external-config`, `external-coverage` and `kustomize/build` |

The meta rules belong to no family. They always run, and judge only the rules that ran.

## Linters

A linter's findings take exemptions and baseline entries like any other finding.

| Tool | Example finding | Lints | Page |
|---|---|---|---|
| `ruff` | `ruff/F401`, `ruff/format` | Python | [Native linters](../linters/native.md) |
| `ty` | `ty/invalid-assignment` | Python types | [Native linters](../linters/native.md) |
| `biome` | `biome/lint/suspicious/noDoubleEquals`, `biome/format` | TypeScript and JavaScript | [Native linters](../linters/native.md) |
| `eslint` | `eslint/no-console` | TypeScript and JavaScript, under the repository's ESLint config | [Native linters](../linters/native.md) |
| `tsc` | `tsc/TS2322` | TypeScript types | [Native linters](../linters/native.md) |
| `rustfmt` | `rustfmt/format` | Rust formatting | [Native linters](../linters/native.md) |
| `clippy` | `clippy/cast_possible_truncation` | Rust | [Native linters](../linters/native.md) |
| `actionlint` | `actionlint/SC2086` | GitHub Actions workflows and action metadata | [Outside linters](../linters/outside.md) |
| `zizmor` | `zizmor/unpinned-uses` | GitHub Actions security | [Outside linters](../linters/outside.md) |
| `shellcheck` | `shellcheck/SC2086` | Shell scripts and composite actions' `run:` steps | [Outside linters](../linters/outside.md) |
| `hadolint` | `hadolint/DL3007` | Dockerfiles | [Outside linters](../linters/outside.md) |
| `tflint` | `tflint/terraform_typed_variables` | Terraform | [Outside linters](../linters/outside.md) |
| `checkov` | `checkov/CKV_DOCKER_2` | Terraform, Dockerfiles, workflows and rendered Kubernetes manifests | [Outside linters](../linters/outside.md) |
| `kube-linter` | `kube-linter/latest-tag` | Rendered Kubernetes manifests | [Outside linters](../linters/outside.md) |
| `kubeconform` | `kubeconform/invalid` | Kubernetes schemas | [Outside linters](../linters/outside.md) |
| `squawk` | `squawk/adding-required-field` | Postgres migrations | [Outside linters](../linters/outside.md) |
| `osv-scanner` | `osv-scanner/<advisory id>` | Dependencies with known advisories, from lockfiles | [Outside linters](../linters/outside.md) |
| `trufflehog` | `trufflehog/Github` | Secrets in tracked files | [Outside linters](../linters/outside.md) |

`kustomize` is not a linter: it renders the Kubernetes manifests that `kube-linter`,
`kubeconform` and `checkov` then read. An outside linter, or `eslint`, that tangle detected reports
`<tool>/not-evaluated` when it cannot evaluate what it was given.

## Severity

A rule of the graph, unused, shape or a11y family takes a `[rules.<id>]` section, where its
severity can be changed or the rule turned off:

```toml
[rules.cycle-type-only]
severity = "warning"   # error | warning | note | off
reason = "the generated client imports types both ways (.minerva/knowledge/2026-01-05-decision-client-types.md)"
```

Every rule runs at `error` without configuration. A severity below it needs a `reason` that cites
a record, as an [exemption](../exemptions.md) does. One that cites none is a `suppression-uncited` finding,
and the rule still runs at `error`. A `reason` without a lowered severity is a config error.
Thresholds, `paths` and `exclude` need no reason.

The other rules take no `[rules.<id>]` section: a section for `baseline`, `suppression-uncited`,
`suppression-unused`, `external-config`, `external-coverage` or `kustomize/build` is an unknown-rule error. A
declarative check sets `severity` in its own `[[checks]]` entry, with no reason needed: the check
is the repository's own.

Only error-level findings make `tangle check` exit `1`.
