# Outside linters

Outside linters cover what is not application source: workflows, shell scripts, containers,
infrastructure, database migrations, dependencies and secrets. tangle detects them from the
files they lint, as it does the [native linters](native.md).

| Tool | Lints |
|---|---|
| `actionlint` | GitHub Actions workflows and action metadata, with shellcheck on every `run:` step |
| `zizmor` | GitHub Actions security, with its pedantic persona |
| `shellcheck` | Shell scripts, and the `run:` steps of composite actions |
| `hadolint` | Dockerfiles |
| `tflint` | Terraform |
| `checkov` | Terraform, Dockerfiles, workflows and rendered Kubernetes manifests |
| `kube-linter` | Rendered Kubernetes manifests |
| `kubeconform` | Kubernetes manifests against their schemas |
| `squawk` | Postgres migrations |
| `osv-scanner` | Dependencies with known advisories, from the repository's lockfiles |
| `trufflehog` | Secrets in tracked files, every detector |

`kustomize` is not a linter. It renders the Kubernetes manifests that `kube-linter`,
`kubeconform` and `checkov` read.

## Detection

No section is needed to turn these on:

| Found | Runs |
|---|---|
| A file under `.github/workflows/` ending `.yml` or `.yaml` | `actionlint`, `zizmor`, `checkov` |
| An `action.yml` or `action.yaml` with a top-level `runs:` | `zizmor`, and `shellcheck` when it is a composite action with `run:` steps |
| A shell script, by extension or shebang | `shellcheck` |
| A Dockerfile | `hadolint`, `checkov` |
| A `.tf` file | `tflint`, `checkov` |
| A kustomization | `kustomize`, which renders it, then `kube-linter` and `checkov` on the render |
| A lockfile `osv-scanner` reads | `osv-scanner` |
| Any file | `trufflehog` |

Two tools need a fact only the repository knows, so detection cannot turn them on. Where they
have something to lint, an `external-coverage` finding asks for the fact once:

| Found | Needs |
|---|---|
| A kustomization | `kubernetes-version` in `[external.kubeconform]` |
| A `.sql` file under a `migrations` directory | `assume-in-transaction` in `[external.squawk]` |

A section supplies facts, and replaces what detection chose for that tool. Naming a tool that
has nothing to lint is an error, so a section also says "this must find something".

### Switching one off

A tool is switched off only with a reason that cites a record:

```toml
[external.osv-scanner]
enabled = false
reason = "dependency names stay in this network (.minerva/knowledge/2026-12-25-decision-no-osv-queries.md)"
```

Its files then count as covered. Switching `kustomize` off also leaves out `kube-linter`,
`kubeconform`'s finding and checkov's Kubernetes checks.

## Options

```toml
[external.actionlint]
runner-labels = ["ubuntu-8-core"]   # self-hosted or larger runner labels
[external.zizmor]                   # online = true to also run online audits
[external.shellcheck]               # composite-actions = false to skip action `run:` steps
[external.hadolint]
[external.tflint]
[external.checkov]
may-evaluate-nothing = ["terraform"] # checkov has no check for any resource type used there
[external.kustomize]
under = ["infra/k8s"]               # default: the whole repository
kubectl = "v1.36.3"                 # its embedded kustomize must be tangle's
crds = ["infra/lint/crds"]          # CRDs the cluster installs, for schemas only
vendored = ["infra/k8s/addons"]     # third-party output: schema-checked, not style-linted
min-roots = 15                      # discovery finding fewer roots is a run error
[external.kube-linter]
[external.kubeconform]
kubernetes-version = "1.36.0"
[external.squawk]
assume-in-transaction = true        # required: does your migration runner wrap each file in BEGIN/COMMIT?
paths = ["db/migrations/**/*.sql"]  # default: **/migrations/**/*.sql
pg-version = "18"                   # the server's major version, when squawk's rules depend on it
[external.osv-scanner]
[external.trufflehog]               # offline and unverified: nothing is sent anywhere
```

## Pinned and verified

Each tangle release pins one version of every outside tool.

- **The cache.** A tool runs from tangle's cache: `$TANGLE_CACHE`, else
  `$XDG_CACHE_HOME/tangle`, else `~/.cache/tangle`. It is fetched on first use.
- **The catalog** records, per tool and platform, the release download's sha256 (checked
  against upstream's checksum file where one exists) and the extracted binary's.
- **Every run re-hashes** the cached binary. A mismatch is a run error, never a silent
  re-fetch.
- **Sources** are tried in order: the upstream release (for `tsgolint`, its npm package), a PyPI
  wheel, then `go install` of a module whose `h1:` sum is recorded.
- **checkov** is a `uv` virtual environment installed with `--require-hashes` from a
  compiled-in lock and verified file by file, so it needs `uv` on `PATH`.
- **Your own binary.** `TANGLE_TOOL_<NAME>` points at a binary of your own, which must report
  the pinned version (`tsgolint` reports none, so it must be the same bytes).

`tangle tools list` shows each tool's pinned version and cache state, `tangle tools fetch`
fetches ahead of time, and `tangle tools verify` hashes every cached tool against the catalog.

## Strictness is tangle's

Every check runs at its lowest severity:

| Tool | Runs with |
|---|---|
| `shellcheck` | `--enable=all --severity=style` |
| `zizmor` | The pedantic persona |
| `kube-linter` | Every built-in check |
| `kubeconform` | `-strict` |
| `tflint` | Failing at notice |
| `squawk` | Every rule, the 26 opt-in ones included |

tangle passes each tool its settings itself: most get a config tangle writes into a per-run
scratch directory, `zizmor` and `shellcheck` run with their config file turned off, and
`kubeconform` and `trufflehog` are driven by flags alone. `SHELLCHECK_*`, `CKV_*`, `TFLINT_*`
and the like are cleared from the environment. The aim is that neither a repository's config
files nor a developer's dotfiles change what counts.

Turning a check off is an [`[[exemptions]]`](../exemptions.md) entry with a cited reason. A
tool's inline directive (`# shellcheck disable=`, `# hadolint ignore=`, `checkov:skip=` and
the like) is held to the same citation rule.

## Kustomize

- A root is a kustomization no other one references.
- Roots render once, in parallel, with the pinned kustomize.
- kube-linter, kubeconform and checkov read the renders, and a finding names the root's
  kustomization and the object (`Deployment/ns/name: …`).
- kubeconform validates custom resources against schemas generated from every CRD the renders
  or `crds` hold, closed the way its own strict core schemas are.

A detected kustomization that does not build (a Helm chart, a template, a remote base that is
gone) is one `kustomize/build` finding. The linters that read the cluster (`kube-linter`,
`kubeconform` and checkov's Kubernetes checks) are then skipped for that run, and every other
linter still runs. Fixing it or leaving it out with `exclude` brings them back. Exempting the
finding with a cited reason does not: the summary then says what was not fully checked. With an `[external.kustomize]` section, a
kustomization that does not build ends the run.

## squawk

squawk lints Postgres migrations with every rule on, the 26 opt-in ones included
(`require-table-schema`, `ban-drop-index`, `ban-add-column` and others).

Its options are facts about the repository, never strictness:

- **`assume-in-transaction` has no default**, because only your migration runner knows the
  answer, and 14 of squawk's rules read it (`transaction-nesting`,
  `ban-concurrent-index-creation-in-transaction`, `constraint-missing-not-valid`,
  `prefer-robust-stmts` and others). A wrong value hides real findings or reports false ones.
- A `paths` entry that selects no `.sql` file is an error.
- `-- squawk-ignore` comments are held to the citation rule.

## When a tool cannot evaluate its input

A detected tool that fails on what it was given (a file it cannot parse, a report it did not
print) is one `<tool>/not-evaluated` finding, such as `hadolint/not-evaluated`, and the other
linters still run. A tool that cannot be fetched, verified or started ends the run, detected or
not.

A tool with an `[external.<tool>]` section is held harder. A run stops when:

- the tool fails on what it was given;
- it has nothing to lint;
- a checkov run left a workflow, Dockerfile or rendered root without a single check result,
  unless `may-evaluate-nothing` names that framework. Detected, checkov accepts Terraform it
  has no check for.

A linter that silently linted nothing would look the same as a clean result, so tangle treats
it as a failure.

## `external-coverage`

- Every Terraform file, Dockerfile, workflow or action, shell script (by extension or shebang)
  and kustomization must reach an enabled tool, or one switched off with a cited reason.
- Every YAML file beside a kustomization must be reached by one. An orphan manifest is a
  finding.
- A repository with something for `kubeconform` or `squawk` to lint must give the fact each
  needs, or switch it off.

Source files are covered by the [native linters](native.md#external-coverage).

## Network

Some outside tools use the network at run time: tangle's first-use fetch, `osv-scanner`'s
advisory queries, `kubeconform`'s schema downloads and `kustomize`'s remote bases.
[How a run executes](../how-a-run-executes.md#network) lists them.
