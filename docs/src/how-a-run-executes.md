# How a run executes

This page follows one `tangle check` from the command line to the exit code, in the order the
code takes the steps, and then says what a run reads, executes and contacts.

## The steps

### 1. Open the project

- `tangle.toml` is loaded from the project root, or from `--config`. Without one, every setting
  takes its default. An unknown top-level key is an error.
- The files are listed. In a git work tree these are the files git shows: tracked files, plus
  untracked files that are not ignored. A tracked file deleted from the working tree is left
  out. Outside git, or when git ignores the project root itself, tangle walks the tree and
  skips what a `.gitignore` or `.ignore` excludes.
- Files matching `exclude` are dropped, and the list is sorted.

A finding a linter reports about a file is kept only when that file is on the list. The
linters find files their own way (cargo and tsc follow their own module graphs), so a linter
can still read a file that `exclude` drops.

### 2. Assemble the rules

- The built-in rule plugins are created: the import-graph rules, unused code, file shape and
  React Native accessibility.
- The declarative checks are built from the `[[checks]]` entries, and the linters from the
  `[external.<tool>]` sections.
- Config is read while the rules are assembled, so some mistakes stop the run here, before any
  rule runs:
  - an unknown tool name;
  - a malformed `enabled` or `reason`;
  - a malformed `[[checks]]` entry (its id, kind, message or the shape of its selectors);
  - whatever a tool's own section reader rejects at this point (Ruff's and Biome's `format`
    and `rule-options` keys, for example).

  This step is not a full validation of the config. Other mistakes are reported by
  whichever step reads the value.
- [Language detection](linters/native.md#detection) is applied here, for native and
  [outside](linters/outside.md#detection) linters: one that detection finds something to lint
  for is added even when no section names it, unless its
  section switches it off with `enabled = false` and a cited reason. ESLint is
  detected from its flat configs where a `package.json` declares it, and oxlint from the tsc projects
  that lock TypeScript 6 or later. `kubeconform` and `squawk` need a fact, so
  they too are added only by their section.

### 3. Apply `--only`

- Each `--only` name must be a family, or the id of a rule, a declarative check or a linter
  that exists in this run (`eslint` stands for the `eslint/…` findings). Any other name is an
  error that lists the valid ones. A linter this project does not run is not a valid name, except `oxlint` where tsc
  projects were left out: the run then says why.
  `external-coverage` is one only when a linter or kustomize is assembled, and
  `external-config` only when Ruff, ty, Biome, oxlint, clippy or rustfmt is.
- The meta rules (`suppression-uncited`, `suppression-unused`, `baseline`) always stay
  selected. They judge only the rules that ran.

### 4. Validate `[rules.<id>]`

Every `[rules.<id>]` section is checked against the keys its rule takes. An unknown rule id or
key is an error, even for a rule turned `off`.

An option value of the wrong type is reported in step 5, when a rule that reads it runs.
`severity` is the exception: step 1 reads it, so a value other than `error`, `warning`, `note`
or `off` is an error there.

### 5. Run the rule plugins

The plugins run one after another, in this order:

1. the import-graph rules (and `unresolved-import` under `--strict`, or when `--only` names
   it);
2. unused code;
3. file shape;
4. React Native accessibility;
5. the declarative checks;
6. the linters, native and outside.

Three things to know about this step:

- **The import graph is built by the first rule that asks for it**, and not at all when no
  selected rule needs it (`--only declarative`, for example). Building it means:
  1. each language plugin (Rust, TypeScript/JavaScript, Python) detects whether the project
     holds its files and discovers its modules;
  2. facts are extracted from every module in parallel: imports, exports, complexity;
  3. imports are resolved to modules, and anything else is recorded as external or unresolved;
  4. re-exports are seen through, so an import of a facade becomes an edge to the module that
     defines the name;
  5. edges are merged per pair of modules and kind: runtime, deferred or type-only.

  [Languages](languages.md) describes how each language is read.
- **The linters' jobs run in one pool**, `--jobs` wide, largest first. While the jobs are
  planned, a catalog tool that is not yet in tangle's cache is fetched and verified against the
  catalog before it runs. See [Outside linters](linters/outside.md).
- **A detected outside linter, ESLint or oxlint that fails on its input is a finding**, `<tool>/not-evaluated`,
  and a detected kustomization that does not build is a `kustomize/build` finding; the other
  linters still run. With a section for the tool, the same failure ends the run.
- **Some config mistakes are found only now**, when the rule, check or tool that reads the
  value runs: an option value of the wrong type in a `[rules.<id>]` section, a `files` check's
  globs, the floors of a check that is not turned off, rustfmt's style keys and clippy's
  rule-option keys, a squawk `paths` glob that is invalid or matches no file, a tsc project
  that is not a file, a `kubectl` version kustomize cannot use. Such a mistake is reported
  after the earlier plugins ran. It is not reported at all in a run that never reads the value:
  `tangle check --only graph`, for example, runs no check and plans no tool.

Findings of rules `--only` left out are dropped, and the rest are sorted by file, position and
rule id.

### 6. Apply exemptions

- Each finding is matched against the inline `tangle: allow` comments and the `[[exemptions]]`
  entries. A finding with a valid exemption is removed and counted.
- An exemption that falls short of the citation rule becomes a `suppression-uncited` finding
  and exempts nothing. One that exempts nothing becomes a `suppression-unused` finding.
- A `severity` below `error` that cites no record is a `suppression-uncited` finding too, whatever
  `--only` selects, and the rule ran at `error`.
- An `[[exemptions]]` entry that names an unknown rule, or whose `path` is not a valid glob, is
  an error here, whatever `--only` selects.

See [Exemptions](exemptions.md).

### 7. Compare with the baseline

- The baseline is `--baseline FILE`, else `tangle-baseline.json` at the project root when it
  exists. `--no-baseline` skips this step.
- Only the entries of rules that ran are held. Neither an entry nor an exemption is called stale
  or unused when the linter it belongs to could not evaluate its input.
- Findings the baseline accepts are removed. What is left is **new** or **worsened**.
- Under the exact ratchet, an entry above what is measured is **stale** and becomes a
  `baseline` finding.
- Under either ratchet, a `[baseline.ceiling]` that differs from its entries' total is a
  `baseline` finding.

See [Baselines](baselines.md).

### 8. Render and exit

- The findings are rendered as text, SARIF or JSON, to stdout or to `--output`.
- A summary says how many findings were exempted and how many the baseline accepted, and how
  many of Ruff's rules are on when `only` names them. It also names the tsc projects oxlint was not
  run on, with the reason.
- The exit code is `1` when any reported finding is at error level, else `0`. An error in any
  earlier step exits `2` with a message starting `tangle: error:`.

## What a run touches

Each statement below is true for the part of a run it names, and not beyond it.

### Reading only

tangle's own rules execute nothing from the repository:

- the import-graph rules, file shape, unused code and React Native accessibility parse source
  files and read manifests,
  lockfiles and config files;
- no declarative check runs code from the repository.

Reading is not limited to the file list. Import resolution reads the tsconfig files a
`tsconfig.json` extends, including a base that lives in an installed package. When that package
is not installed, the `paths` it declares are missing, so the graph, and the rules built on it,
can differ before and after an install. The unused-code rules themselves take dependencies and
peers from `package.json` files and the committed lockfile, not from `node_modules`.

### Repository code that runs

Some linters run code the repository controls. This list is what has been observed, not a
guarantee about the other tools:

- **ESLint** runs from `node_modules/.bin` and loads the repository's own config and the npm
  plugins it names.
- **tsc** runs from `node_modules/.bin`, and once more per project (`--showConfig`) to tell oxlint
  which files the project includes.
- **clippy** runs as `cargo clippy`, so build scripts and proc macros run, under the
  repository's `.cargo/config.toml`.
- **rustfmt** runs as `cargo fmt`.

Cargo reads the repository's `.cargo/config.toml` first, so an `[alias]` named `clippy` or `fmt`
there takes the place of the tool: the repository's own command runs instead, and its findings
are not the tool's.

Run `tangle check` on a repository you would run `npm test` or `cargo build` on. To skip the
linters, run `tangle check --only graph,unused,shape,a11y,declarative`.

### Configuration

tangle writes the configs of the linters it owns, and these lint config files and environment
variables do **not** reach a run:

- `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `ty.toml`, `[tool.ty]`, `biome.json` and
  `biome.jsonc` (nested ones included), `clippy.toml`, `.clippy.toml`, `rustfmt.toml`,
  `.rustfmt.toml`, `.oxlintrc.json`, `.oxlintrc.jsonc`, `oxlint.config.ts`;
- `RUFF_*`, `TY_*`, `BIOME_*`, `OXLINT_*`, `OXC_*`, `TSGOLINT_*`, `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`
  and the `CLIPPY_*` variables.

There is one known exception: `.cargo/config.toml` can force a variable on cargo's children
(`[env]` with `force = true`). A `CLIPPY_CONF_DIR` forced there makes clippy read the
`clippy.toml` it points at.

Other configuration is still read:

- ESLint's own config, which is the one linter config a repository keeps;
- each tsconfig tsc and oxlint run under, with tangle's strict flags applied over it;
- Rust flags and other build configuration in `.cargo/config.toml`;
- Cargo's `[lints]` table, which cannot relax the clippy groups tangle passes;
- `pyproject.toml`, for Ruff's `target-version` and first-party `src` and for ty's
  `python-version`;
- ty's virtual environment: `VIRTUAL_ENV`, else the nearest `.venv`;
- `Cargo.toml`, for rustfmt's edition.

tangle passes each outside linter its settings in one of three ways:

- actionlint, hadolint, tflint, checkov, kube-linter, osv-scanner and squawk get a config
  tangle writes into a per-run scratch directory;
- zizmor and shellcheck run with their config file turned off;
- kubeconform and trufflehog are driven by flags alone.

The configuration variables tangle knows these tools read (`SHELLCHECK_*`, `HADOLINT_*`,
`CKV_*`, `TFLINT_*`, `SQUAWK_*`, `ACTIONLINT_*`, `ZIZMOR_*` and a few more) are cleared. See
[Native linters](linters/native.md) and [Outside linters](linters/outside.md).

### Network

This is what tangle's own code and flags show reaching the network. It is not a sandbox
guarantee.

- **tangle fetches a catalog tool that is missing from its cache** on first use, during step 5:
  from the upstream release, an npm tarball (`tsgolint`), a PyPI wheel or `go install`, or with
  `uv` for checkov. Each is verified against the catalog. `tangle tools fetch` does this ahead of time, so a later run
  fetches nothing. A tool that `TANGLE_TOOL_<NAME>` points at is not fetched: tangle checks
  only that it reports the pinned version, or for `tsgolint` that it is the same bytes.
- **osv-scanner** queries the OSV service with the package names and versions in the
  repository's lockfiles. It runs whenever the repository has a lockfile it reads, unless
  [switched off](linters/outside.md#switching-one-off).
- **kubeconform** downloads Kubernetes schemas from its default schema location and caches
  them under tangle's cache.
- **clippy** runs cargo without `--offline`, so cargo may download crates, and the build
  scripts and proc macros it runs may use the network.
- **rustup** may download the toolchain `rust-toolchain.toml` pins when cargo runs.
- **kustomize** fetches any remote base a kustomization names.
- **zizmor** is offline unless `online = true`.
- **checkov** runs with `--skip-download` and with external module downloads off.
- **trufflehog** runs without updating itself and without verifying what it finds, so it sends
  nothing.

A tool tangle runs, and repository code a native linter runs (an ESLint plugin, a build
script), may use the network in ways tangle does not control.

## The other commands

- `tangle baseline` runs steps 1 to 6 and writes the findings to the baseline file instead of
  reporting them. With `--lower` it compares them with the existing baseline, lowers or drops
  entries and lowers the matching `[baseline.ceiling]` values, and exits `1` while new or
  worsened findings remain. Without `--lower` it writes nothing and exits `2` when a detected
  linter could not evaluate its input.
- `tangle metrics` and `tangle graph` run step 1 and build the import graph, then print its
  metrics or the graph itself.
- `tangle import` runs step 1, reads the linter configs git shows and edits `tangle.toml`. It runs no
  linter and fetches nothing.
- `tangle sync` runs step 1, assembles the linters as step 2 does and writes config files.
- `tangle format` is described on the [Formatting](linters/formatting.md) page.
