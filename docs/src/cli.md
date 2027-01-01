# Command line

```sh
tangle check                 # analyze the current directory; exit 1 on error findings
tangle check path/to/repo --format sarif -o tangle.sarif
tangle check --strict        # also fail on imports tangle could not resolve
tangle check --only banned-edges,independence   # run a subset of rules
tangle check --only shape    # or a family: graph, unused, shape, a11y, declarative, external
tangle check --only eslint   # or one native linter
tangle check --jobs 4        # linter pool width (default: one per core)
tangle baseline              # accept the current findings (writes tangle-baseline.json)
tangle baseline --lower      # lower or drop entries above what is measured; never add one
tangle metrics               # coupling metrics per module, directory and package (JSON)
tangle graph                 # dump the dependency graph as JSON
tangle rules                 # list rules
tangle tools list            # outside tools: pinned version and cache state
tangle tools fetch           # fetch the tools this repository uses (--all for every one)
tangle tools verify          # hash every cached tool against the catalog; exit 1 on a mismatch
tangle import                # move existing linter configs into tangle.toml (--dry-run: print only)
tangle sync                  # write the owned tools' configs for editors (--check: exit 1 on drift)
tangle format                # write what Biome, ruff format and rustfmt would change
tangle format src/app.ts lib/   # only these files, and the files under lib/
```

## Exit codes

| Code | Meaning |
|---|---|
| `0` | No error-level finding |
| `1` | At least one error-level finding |
| `2` | Tool error: a bad config, a selector that selected nothing, a linter that could not run. The message starts with `tangle: error:` |

A finding at `warning` or `note` severity is reported and does not change the exit code.

## `tangle check [PATH]`

Analyze a project and report findings. `PATH` is the project root and defaults to the current
directory. [How a run executes](how-a-run-executes.md) describes what happens.

| Flag | Meaning |
|---|---|
| `--format text\|sarif\|json` | Output format. Default `text`. |
| `-o`, `--output FILE` | Write the report to a file instead of stdout. |
| `--strict` | Treat unresolved imports as findings (`unresolved-import`). |
| `--only NAMES` | Run only these rule ids, tools or families (`graph`, `unused`, `shape`, `a11y`, `declarative`, `external`). Repeatable or comma-separated. An unknown name is an error. |
| `--config FILE` | Config file. Default `<PATH>/tangle.toml` when present. |
| `--baseline FILE` | Baseline file. Default `<PATH>/tangle-baseline.json` when present. Only new or worsened findings are reported. |
| `--no-baseline` | Ignore any baseline and report every finding. Conflicts with `--baseline`. |
| `--jobs N` | How many linter jobs run at once. Default: one per core. |

### Output formats

- **`text`**: one block per finding (`error[rule-id] message`, then `--> file:line:column` and
  any related locations), then a summary.
- **`sarif`**: SARIF 2.1.0, for code-scanning hosts and the [Qlty plugin](qlty.md).
- **`json`**: the findings as JSON.

With `sarif` or `json`, the summary line (how many findings were exempted or accepted by the
baseline, and how many Ruff rules are on when `only` names them) goes to stderr, so stdout stays a valid document.

### `--only`

`--only` narrows which rules run. It never narrows the findings *about* those rules: the
`suppression-uncited`, `suppression-unused` and `baseline` findings always run, and judge only
the rules that ran. A baseline entry for a rule that did not run is neither held nor reported
stale.

| Name | Selects |
|---|---|
| `graph` | The import-graph rules |
| `unused` | `unused-file`, `unused-export`, `unused-dependency`, `undeclared-dependency` |
| `shape` | `one-export`, `file-length`, `copied-code`, `cognitive-complexity` |
| `a11y` | `a11y-pressable-role-or-label`, `a11y-valid-role`, `a11y-image-description`, `a11y-text-input-label` |
| `declarative` | Every `[[checks]]` entry |
| `external` | Every native and outside linter |
| a rule id | That rule, such as `banned-edges`, or a check's `id`. `external-coverage` is valid only when a linter or kustomize is assembled, and `external-config` only when Ruff, ty, Biome, oxlint, clippy or rustfmt is |
| a tool name | That linter's findings, such as `eslint` for `eslint/…`. Only a linter this project runs (detected or configured) is a valid name, or `oxlint` where every tsc project was left out: the run then says why |

## `tangle baseline [PATH]`

Accept the current findings: write them to a baseline file. See [Baselines](baselines.md).

| Flag | Meaning |
|---|---|
| `-o`, `--output FILE` | Baseline file. Default `<PATH>/tangle-baseline.json`. |
| `--lower` | Lower or drop stale entries only, and the matching ceilings. Never adds or raises an entry, and exits `1` while new or worsened findings remain. |
| `--strict` | Include `unresolved-import` findings. |
| `--jobs N` | How many linter jobs run at once. |
| `--config FILE` | Config file. |

Without `--lower` it prints each rule's entry total, the number a `[baseline.ceiling]` takes.

## `tangle metrics [PATH]`

Print coupling metrics per module, directory and package as JSON: the distributions to tune
`[rules.coupling]`, `[rules.barrel-fan-out]` and `[rules.hotspots]` against. Takes `--config`.

## `tangle graph [PATH]`

Print the dependency graph as JSON: the modules and the edges between them, each with its
kind. Takes `--config`.

## `tangle rules`

List the built-in rules: id, default severity and a one-line summary. Declarative checks,
linter findings and the rules about linters (`external-config`, `external-coverage`, `kustomize/build`) are
not listed, because they come from a project's config and files.

## `tangle tools`

The tools tangle fetches. See [Outside linters](linters/outside.md) for the catalog and the
cache.

| Command | Does |
|---|---|
| `tangle tools list` | Every catalog tool, its pinned version, and what the cache holds. |
| `tangle tools fetch [NAMES]` | Fetch tools into the cache. Default: the ones the config enables, detected or configured. `--all` for every catalog tool; `--force` to replace a cached copy even when it verifies. |
| `tangle tools verify [NAMES]` | Check cached tools byte for byte against the catalog. Default: the same set as `fetch`. Exits `1` when one is missing or does not match. `--all` for every catalog tool. |

`fetch` and `verify` take `--path DIR` (the project root, default `.`) and `--config FILE`.

## `tangle import [PATH]`

Write the settings of the linter and formatter configs the repository has into `tangle.toml`, and
report what became of each one. See [Importing linter configs](importing.md).

| Flag | Meaning |
|---|---|
| `--reason TEXT` | Write each rule a config turns off for some paths as an exemption with this reason, which must cite a record. |
| `--dry-run` | Print what would be written, and write nothing. |
| `--config FILE` | Config file to write. Default `<path>/tangle.toml`, made if there is none. |

Exits `0` whatever could not be imported, and `2` when nothing could be written, such as for a
`--reason` that cites no record.

## `tangle sync [PATH]`

Write the configs of the tools tangle owns into the repository, from `tangle.toml`, so editors
run what `tangle check` runs. See [Editors](editors.md).

| Flag | Meaning |
|---|---|
| `--check` | Write nothing; exit `1` when a synced file is missing or differs. |
| `--config FILE` | Config file. |

## `tangle format [PATHS]`

Write the formatting `tangle check` judges. See [Formatting](linters/formatting.md).

| Argument | Meaning |
|---|---|
| `PATHS` | Files and directories to format, relative to the current directory. Default: every file `tangle check` judges for formatting. |
| `--path DIR` | Project root. Default `.`. |
| `--config FILE` | Config file. Default `<path>/tangle.toml` when present. |

Unlike `tangle check [PATH]`, whose argument is the project root, the arguments here are files
and directories to format. Exit `0`, or `2` when a tool fails or cannot run.
