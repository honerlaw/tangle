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
| `one-export` | shape | off until configured | A file exporting more functions than `max` |
| `file-length` | shape | off until configured | A file longer than the limit its glob sets |
| `copied-code` | shape | off until configured | Copied tokens between two files, or inside one |
| `cognitive-complexity` | shape | off until configured | A function whose cognitive complexity exceeds `max` |
| `unused-file` | unused | off until configured | A source file no entry reaches through imports |
| `unused-export` | unused | off until configured | A TypeScript/JavaScript export no import in the project uses |
| `unused-dependency` | unused | off until configured | An npm dependency nothing imports, runs or configures |
| `undeclared-dependency` | unused | off until configured | An npm package imported without being declared |
| `external-config` | external | error | A lint config file, or a repository install of a tool tangle owns, that disagrees with what tangle runs |
| `external-coverage` | external | error | A file a linter should cover that reaches no enabled tool |
| `kustomize/build` | external | error | A detected kustomization that does not build, so the Kubernetes linters did not run |
| `suppression-uncited` | meta | error | An exemption without `permanent:`, a reason of three or more words, or an existing record it cites |
| `suppression-unused` | meta | error | An exemption that exempts no finding |
| `baseline` | meta | error | A baseline entry above what is measured, or a ceiling that differs from its entries' total |

`tangle rules` prints these with their default severities, except `external-config`,
`external-coverage` and `kustomize/build`, which exist only once a project's linters are assembled.

Where each is explained:

- graph: [Import-graph rules](import-graph.md) and [Import bans](import-bans.md);
- shape: [File shape](file-shape.md);
- unused: [Unused code](unused-code.md);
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
`kubeconform` and `checkov` then read. An outside linter tangle detected reports
`<tool>/not-evaluated` when it cannot evaluate what it was given.

## Severity

A rule of the graph, unused or shape family takes a `[rules.<id>]` section, where its
severity can be changed or the rule turned off:

```toml
[rules.cycle-type-only]
severity = "warning"   # error | warning | note | off
```

The other rules take no `[rules.<id>]` section: a section for `baseline`, `suppression-uncited`,
`suppression-unused`, `external-config`, `external-coverage` or `kustomize/build` is an unknown-rule error. A
declarative check sets `severity` in its own `[[checks]]` entry.

Only error-level findings make `tangle check` exit `1`.
