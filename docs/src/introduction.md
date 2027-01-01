# tangle

tangle is one conventions engine for a repository that holds Rust, TypeScript/JavaScript and
Python. A single command, `tangle check`, builds a module dependency graph with
[tree-sitter](https://tree-sitter.github.io/), runs its own rules over that graph and over the
files, runs the language linters and a set of outside linters at their strictest, and reports
everything as one list of findings in text, JSON or SARIF.

Every finding ends in one of three places:

- it is **fixed**;
- it is accepted for good by an [exemption](exemptions.md) whose reason cites a record;
- it is held as pending by an exact [baseline](baselines.md) that can only shrink.

## What tangle looks for

| Family | Looks for | Page |
|---|---|---|
| Import graph | Import cycles, coupling and god modules, re-export fan-out, complexity × coupling hotspots, layering, banned imports, groups that must stay independent, unresolved imports | [Import-graph rules](rules/import-graph.md), [Import bans](rules/import-bans.md) |
| File shape | Too many exports in a file, files that are too long, copied code, functions whose cognitive complexity is too high | [File shape](rules/file-shape.md) |
| Unused code | Unused files, unused exports, unused npm dependencies, undeclared npm dependencies | [Unused code](rules/unused-code.md) |
| React Native accessibility | Pressables with neither a role nor a label, invalid roles, images with no description, text inputs with no label | [React Native accessibility](rules/react-native-a11y.md) |
| Declarative checks | Conventions you state in `tangle.toml`: values that must agree across files, code patterns, coverage lists, required and forbidden files | [Declarative checks](rules/declarative-checks.md) |
| Native linters | What Ruff, ty, Biome, oxlint, ESLint, tsc, rustfmt and clippy report, with every stable rule on; tool configs that drifted; source files no tool covers | [Native linters](linters/native.md), [Formatting](linters/formatting.md) |
| Outside linters | Problems in workflows, shell scripts, Dockerfiles, Terraform, Kubernetes manifests, Postgres migrations, dependencies and secrets | [Outside linters](linters/outside.md) |
| Meta | Exemptions that cite nothing or exempt nothing, baseline entries above what is measured | [Rules overview](rules/overview.md) |

The [rules overview](rules/overview.md) lists every rule id with its default.

## How it runs

`tangle check` opens the project, assembles the rules the configuration and the files call
for, runs them, applies exemptions, compares the result with the baseline and exits `0`, `1`
or `2`. [How a run executes](how-a-run-executes.md) walks through each step, and says which
parts of a run execute repository code or reach the network.

## Where to start

- [Install](install.md) tangle by version and checksum.
- Run `tangle check` and read the [command line](cli.md) reference.
- Every rule is on, at a strict default. Set other limits in [`tangle.toml`](configuration.md).
- Adopting tangle on an existing codebase: write a [baseline](baselines.md), then shrink it.

Languages: Rust, TypeScript/JavaScript and Python, in one graph per run. See
[Languages](languages.md) for how each is read.

Releases and development are described in the repository's
[README](https://github.com/honerlaw/tangle#releases).
