# Native linters

One config for the language linters. tangle runs eight of them and reports what they find as
ordinary findings.

| Tool | Name | Lints | Runs from | Config |
|---|---|---|---|---|
| Ruff | `ruff` | Python, lint and format | tangle's catalog, pinned | tangle writes it |
| ty | `ty` | Python types | tangle's catalog, pinned | tangle writes it |
| Biome | `biome` | TypeScript and JavaScript, lint and format | tangle's catalog, pinned | tangle writes it |
| oxlint | `oxlint` | TypeScript, type-aware rules only | tangle's catalog, pinned | tangle writes it |
| ESLint | `eslint` | TypeScript and JavaScript | The repository's `node_modules` | The repository's own |
| tsc | `tsc` | TypeScript types | The repository's `node_modules` | The repository's tsconfig, with strict flags forced |
| rustfmt | `rustfmt` | Rust formatting | The repository's Rust toolchain | tangle writes it |
| clippy | `clippy` | Rust | The repository's Rust toolchain | tangle writes it |

- Ruff, ty, Biome and oxlint are **owned**: tangle runs them from its catalog, at pinned versions
  verified by checksum, under a config it writes from `tangle.toml`.
- tsc, rustfmt and clippy run from the repository's own install, because they must match the
  TypeScript and Rust the build uses. tangle sets their strictness and writes rustfmt's and
  clippy's configs.
- ESLint is the one tool that brings its own config: its rules come from npm plugins, so
  tangle cannot own its rule set.

The name in the table is what `--only` and `[external.<name>]` take.

## Detection

No section is needed to turn these on: tangle runs each language's linters on what it finds.

| Found | Runs |
|---|---|
| `.rs` files and a `Cargo.toml` | clippy (`--workspace`) and rustfmt, once per Cargo workspace root: a `Cargo.toml` with `[workspace]`, a package outside every workspace, or one its workspace excludes. A package inside a workspace that neither lists nor excludes it (a test fixture) is skipped: cargo refuses to build it there |
| `.py` / `.pyi` files | Ruff over every Python file; ty once per `pyproject.toml` project, or at the root when there is none |
| `.ts` `.tsx` `.mts` `.cts` `.js` `.jsx` `.mjs` `.cjs` files | Biome over every such file; tsc once per `tsconfig.json` under a `package.json` that declares `typescript`. A solution-style one (`"files": []`, no `include`) gives way to the projects its `references` name (Vite's `tsconfig.app.json` and `tsconfig.node.json`) |
| The tsc projects above that lock TypeScript 6 or later | oxlint, for its type-aware rules ([below](#type-aware-typescript-rules)) |
| `eslint.config.{js,mjs,cjs,ts,mts,cts}` under a `package.json` that declares `eslint` | ESLint, once per config directory that has a TypeScript or JavaScript file of its own, each run leaving out the directories nested configs take |

ESLint's legacy `.eslintrc*` configs are not detected: ESLint 9 dropped them. With an
`[external.eslint]` section, detection steps aside and ESLint runs at the section's `roots`, or at
the project root when it names none.

A section supplies facts, and `roots` (`projects` for tsc) replaces what detection chose. A
section without `roots` for a language the repository does not have runs nothing.

Which tsconfigs a repository typechecks is its own project shape: list `projects` when its
typecheck runs another name (`tsconfig.test.json`) or skips a `tsconfig.json` detection would
take (a root one that only serves an editor).

### Switching a detected tool off

A detected tool is switched off only with a reason that cites a record, as an exemption's
does:

```toml
[external.tsc]
enabled = false
reason = "the frontend typechecks in its own build (.minerva/knowledge/2026-12-14-decision-frontend-typechecks-in-vite.md)"
```

A reason that cites no record is a `suppression-uncited` finding, and the tool still runs. A
tool switched off with a cited reason counts as covering its files.

## Sections

```toml
[external.ruff]
format = { line-length = 100, quote-style = "single" }   # formatter style
[external.ruff.rule-options.isort]
known-first-party = ["pipeline"]
[external.ty]
roots = ["packages/pipeline"]     # its projects; default "."
[external.biome]
format = { indent-style = "space", line-width = 120 }
[external.biome.rule-options.noReactNativeRawText]
skip = ["Text", "Paragraph"]

[external.eslint]
roots = [".", { dir = "packages/frontend", paths = ["src"], warnings = false }]
[external.tsc]
projects = ["packages/api/tsconfig.json", "packages/api/tsconfig.test.json"]
[external.rustfmt.style]
max_width = 120
[external.clippy.rule-options]
disallowed-methods = ["std::process::exit"]
```

## Every stable rule, at error

- **Ruff** selects `ALL` without preview, unless a cited `only` names
  [the groups to run](#ruff-a-group-at-a-time).
- **ty** sets every rule to error.
- **Biome** turns on every stable rule, and a framework's rules (React, Next.js, Vue, test
  runners: Biome's domains) when a `package.json` depends on that framework.
- **oxlint** runs every stable [type-aware rule](#type-aware-typescript-rules).

Thresholds stay at each tool's defaults. The rules tangle leaves off are listed in the code,
each with its kind:

| Kind | Examples |
|---|---|
| Two rules that contradict each other | Ruff `D203` and `D213` |
| A rule that fights the formatter | Ruff `COM812`, `ISC001` |
| A rule that bans a whole environment | Biome `noNodejsModules`, `useImportExtensions` |
| A duplicate of a tangle rule | Biome `noExcessiveCognitiveComplexity`, `noImportCycles`, `noUndeclaredDependencies`, `noUnresolvedImports` |
| A duplicate of a Biome rule | oxlint `require-await`, `no-for-in-array` |
| A rule a framework requires off, off only in the files it loads | Biome `noDefaultExport` |

tangle never forces two rules that together reject every way of writing the same code.
Whenever tsc runs, Biome's `useLiteralKeys` is off, because tsc's forced
`--noPropertyAccessFromIndexSignature` rejects `env.KEY` on an index-signature type and
`useLiteralKeys` rejects `env["KEY"]`. Read such a property as `env["KEY"]`. Where tsc does not
run, the rule stays on; where it runs, the rule is off in every file, including files outside
every tsc project.

### What a framework requires

A framework loads a route, and a tool loads its config, by the module's default export. So
Biome's `noDefaultExport` is off in the files a framework or tool loads, and on everywhere else:

- each package's framework files, the same ones the [unused-code rules](../rules/unused-code.md)
  count as entries (Next.js, Expo Router, React Router and Remix, SvelteKit, Nuxt, Astro, Gatsby,
  TanStack Router, Docusaurus, Remotion and Storybook files), where that package's `package.json`
  or one above it declares the framework. A file belongs to its nearest `package.json`: a package
  nested inside another's framework directory, such as `modules/foo/` under a Nuxt app, is judged
  by its own paths, so `modules/foo/src/thing.ts` keeps the rule;
- a `<tool>.config.*` file beside a `package.json` or `pyproject.toml`, or at the root;
- a `.<tool>rc.*` file anywhere.

The rule is off in every one of those files, not only in the ones whose framework reads the
default export: a default export in a TanStack route, which exports `Route`, or in a Nuxt
`utils/` file is not reported. A file that React Router's `app/routes.ts` names outside
`app/routes/` keeps the rule, because it is a path, not a shape the synced config can hold
without changing with every route. Exempt it with a citation.

The override is in the run config and in the synced `biome.jsonc` alike, so an editor agrees.

In a file whose nearest `package.json` declares `expo`, tangle drops the `noProcessEnv` and
`noProcessGlobal` findings on a literal `process.env.EXPO_PUBLIC_<NAME>` read. Expo replaces
that expression at build time, only in dot notation, and Metro cannot bundle `node:process`, so
neither rule can be followed there. Neither rule takes an option, so tangle reads the source at
each finding, after Biome runs:

- still reported: a bracket read (`process.env["EXPO_PUBLIC_X"]`), a destructured name, any
  other variable (`process.env.NODE_ENV`), `process.env` alone, any other use of `process`, and
  a write to the variable (`=`, `??=`, `+=`, `++`, `delete`);
- not dropped in a package whose own `package.json` does not declare `expo`, even when one above
  it does.

The synced `biome.jsonc` cannot express this, so Biome in an editor still marks those reads.
Where tsc runs, its forced `--noPropertyAccessFromIndexSignature` reports
`process.env.EXPO_PUBLIC_X` as TS4111 unless the name is declared on `NodeJS.ProcessEnv`
(`interface ProcessEnv { EXPO_PUBLIC_API_URL?: string }` in a declaration file): declare each
name the app reads.

## The repository owns facts, not policy

- `format` takes formatter style, in the tool's own spelling (`semicolons = "asNeeded"` for
  Biome).
- `rule-options` takes only options that name the repository's own entities or can only add
  findings: isort's first-party packages, banned APIs, Biome's `noReactNativeRawText` skip
  list.
- A threshold, an ignore list or a rule level is a config error. Live with a finding through a
  cited [`[[exemptions]]`](../exemptions.md) entry or the [baseline](../baselines.md).
- Ruff's `only`, below, is the one key that narrows which rules run. It needs a cited reason.

The allowlists:

| Tool | `format` | `rule-options` |
|---|---|---|
| Ruff | `line-length`, `indent-width`, `quote-style`, `indent-style`, `line-ending`, `skip-magic-trailing-comma`, `docstring-code-format` | `isort`: `known-first-party`, `known-third-party`, `known-local-folder`, `extra-standard-library`; `flake8-tidy-imports`: `banned-api`, `banned-module-level-imports`; `flake8-import-conventions`: `extend-aliases`, `banned-aliases`, `banned-from`; `flake8-bugbear`: `extend-immutable-calls`; `flake8-type-checking`: `runtime-evaluated-base-classes`, `runtime-evaluated-decorators`; `pep8-naming`: `classmethod-decorators`, `staticmethod-decorators`; `pydocstyle`: `property-decorators` |
| Biome | `indent-style`, `indent-width`, `line-width`, `line-ending`, `bracket-spacing`, `quote-style`, `jsx-quote-style`, `quote-properties`, `trailing-commas`, `semicolons`, `arrow-parentheses`, `bracket-same-line` | `noReactNativeRawText`: `skip`; `noRestrictedImports`: `paths`, `patterns`; `noRestrictedGlobals`: `deniedGlobals`; `noRestrictedTypes`: `types`; `useExhaustiveDependencies`: `hooks` |
| ty | none | none (`roots` names its projects) |
| oxlint | none | none (`projects` names its projects) |
| rustfmt | `style`: rustfmt's stable options (`max_width`, `hard_tabs`, `tab_spaces`, `newline_style`, `use_small_heuristics`, `fn_params_layout`, `reorder_imports`, `reorder_modules`, `use_field_init_shorthand`, `use_try_shorthand`, `match_arm_leading_pipes`, `match_block_trailing_comma`, `merge_derives`, `remove_nested_parens`, `force_explicit_abi`, `style_edition` and the `*_width` heuristics) | none |
| clippy | none | `disallowed-macros`, `disallowed-methods`, `disallowed-names`, `disallowed-types`, `doc-valid-idents` |

Some facts tangle reads for itself: Ruff's `target-version` and first-party `src` come from
the workspace's `pyproject.toml` files, ty's `python-version` from each project's
`requires-python`, and rustfmt's edition from `Cargo.toml`.

## Ruff, a group at a time

An existing codebase can start with some of Ruff's rules and add the rest later:

```toml
[external.ruff]
only = ["F", "B", "ASYNC"]   # groups (F), prefixes (E5) or single rules (F841)
reason = "adopting Ruff a group at a time (.minerva/knowledge/2026-12-30-decision-ruff-rollout.md)"
```

Without `only`, every stable rule runs.

- **Reason.** `only` needs a `reason` that cites a record, as `enabled = false` does. Without one it
  is a `suppression-uncited` finding, and every stable rule runs. The two keys do not go together.
- **Entries.** Each must name a stable rule tangle can run. An unknown, preview or removed code, one
  tangle leaves off (`COM812`), or an old name (`TCH001`, now `TC001`) is a config error.
- **One selection.** `tangle check`, `tangle baseline` and `tangle sync` use it, so an editor on the
  synced `ruff.toml` runs the same rules. The summary of a check says how many are on:
  `ruff: 97 of 811 rules on ([external.ruff] only)`.
- **Adding a group** reports its findings as new, and `tangle baseline` accepts them.
- **Taking a group away** makes its baseline entries stale, which `tangle baseline --lower` drops,
  and its exemptions `suppression-unused`.
- **`noqa`.** A comment that names only rules that are off needs no reason until one of them is on.
  When they are stable rules that `only` leaves off, Ruff's `RUF100` does not call it unused
  either. With `RUF100` on, Ruff may also miss a mistyped code in a `noqa`. A bare `# noqa` is
  judged as ever.
- **Not part of the selection:** syntax errors and `ruff format --check` still run. To leave
  formatting for later, exempt `ruff/format` with a cited reason.

ty, Biome and oxlint have no `only`.

## Type-aware TypeScript rules

`no-floating-promises`, `no-misused-promises`, the `no-unsafe-*` family and
`switch-exhaustiveness-check` need TypeScript's types, which Biome does not read. tangle runs them
with `oxlint` and `tsgolint`, the type checker behind it, both from its catalog. Neither needs an
install in the repository, and they run on TypeScript 7, which typescript-eslint does not load.

```toml
[external.oxlint]
projects = ["packages/api/tsconfig.json"]   # default: the tsc projects it can judge
```

- **Every stable type-aware rule, at error,** and nothing else of oxlint's: Biome covers the rules
  that need no types. The list, generated from the pinned release, is
  `crates/tangle-external/catalog/oxlint-rules.json`. Left off: four that duplicate a Biome rule
  (`require-await`, `prefer-readonly`, `prefer-reduce-type-parameter`, `no-for-in-array`), two that
  contradict one (`promise-function-async`, `non-nullable-type-assertion-style`), and
  `prefer-readonly-parameter-types`, which rejects every parameter of a library type.
- **Which projects.** The tsc projects that lock TypeScript 6 or later: `tsgolint` applies
  TypeScript 7's semantics whatever is installed, and under 5.x it would report false
  `no-unsafe-*` findings. A project must be a `tsconfig.json`, or one that a `tsconfig.json`
  references, because that is how `tsgolint` finds it. The summary of a check names each tsc
  project left out, with the reason. `[external.oxlint] projects` replaces that choice, and runs an
  older TypeScript too.
- **Which files.** Those a project's `files` or `include` names, where the nearest `tsconfig.json`
  above the file leads to that project. Not linted: a file reached only through an import, one
  under a nested `tsconfig.json` that is not a project here, and one whose name contains `.min.`,
  `-min.` or `_min.`, which oxlint takes for a bundle.
- **The flags tangle forces on tsc hold here too,** so a rule does not call `String(parts[0])`
  unnecessary where tsc rejects the code without it. Nothing in the repository is written for it.
- **Install first.** Without the repository's packages every import is untyped and every use of one
  a false finding. So a project whose `typescript` is not installed, or not at the locked version,
  is not linted: it is an `oxlint/not-evaluated` finding (where tsc runs, tsc's own error ends the run
  first). So is a project `tsgolint` cannot load, such as one on `moduleResolution: "node10"`, which
  TypeScript 7 removed. With `[external.oxlint] projects`, a project that is not installed ends the
  run.
- **`oxlint-disable` comments** must cite a record. An `eslint-disable` comment does not silence
  oxlint.

To run an oxlint of your own (its other rules, or `jsPlugins`), switch tangle's off with a cited
reason.

## tsc, clippy and rustfmt, strict by tangle

### tsc

tsc gets every member of the `--strict` family passed explicitly after `-p`, so a tsconfig
that turns one off is still overridden, plus:

`--noUncheckedIndexedAccess`, `--exactOptionalPropertyTypes`, `--noImplicitOverride`,
`--noImplicitReturns`, `--noFallthroughCasesInSwitch`, `--noPropertyAccessFromIndexSignature`,
`--noUnusedLocals`, `--noUnusedParameters`, `--allowUnreachableCode false`,
`--allowUnusedLabels false` and `--forceConsistentCasingInFileNames`.

Flags that change emit or module semantics are left to the tsconfig. A TypeScript too old for
one of them (`--strictBuiltinIteratorReturn` needs 5.6) is a run error naming the version.

tsc reads built workspace dependencies, so build them first, as a `typecheck` script does.

### clippy

- clippy runs `-W clippy::all -W clippy::pedantic` after Cargo's own flags, so a `[lints]`
  table cannot relax them (a `forbid` only makes them stricter).
- Every warning is a finding. Warnings are not denied, because a denied lint stops its crate's
  compilation and leaves the crates that depend on it unchecked.
- Left off: `restriction`, whose lints contradict each other by design; `cargo`, which
  presumes publishing to crates.io; and `nursery`, which is unstable.
- A build that does not run (a failing build script or proc macro) is a run error.

Pedantic lints change between clippy releases, so pin the toolchain in `rust-toolchain.toml`.
A Rust upgrade is then a change of its own that re-baselines.

### What reaches a clippy or rustfmt run

- clippy reads the `clippy.toml` tangle writes, with thresholds at clippy's defaults, unless
  `.cargo/config.toml` forces another `CLIPPY_CONF_DIR` in `[env]` (`force = true`).
  rustfmt reads only the `rustfmt.toml` tangle writes.
- `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS` and the `CLIPPY_*` variables
  do not reach a run.
- Rust flags in `.cargo/config.toml` are build configuration and still apply (a `--cfg` a
  build needs, say). tangle passes `-W warnings` last, so a `-D warnings` there cannot stop a
  crate.

Neither clippy nor rustfmt has a stable per-path config, so their `[[exemptions]]` and
tangle's `exclude` apply in `tangle check` only, like inline `tangle: allow` comments: an
editor still shows those findings. See [Editors](../editors.md).

## No other config is read

For the tools tangle writes a config for, these do not reach a run:

- `ruff.toml`, `.ruff.toml`, `[tool.ruff]`;
- `ty.toml`, `[tool.ty]`;
- `biome.json` and `biome.jsonc`, nested ones included;
- `clippy.toml`, `.clippy.toml` (unless `.cargo/config.toml` forces `CLIPPY_CONF_DIR`, as
  above), `rustfmt.toml`, `.rustfmt.toml`;
- `.oxlintrc.json`, `.oxlintrc.jsonc` and `oxlint.config.ts`, nested ones included;
- the `RUFF_*`, `TY_*`, `BIOME_*`, `OXLINT_*`, `OXC_*` and `TSGOLINT_*` variables.

ESLint's config and the tsconfigs are the repository's own and are read.
[How a run executes](../how-a-run-executes.md#configuration) lists everything that is still
read.

### `external-config`

`external-config` reports:

- a config file `tangle sync` did not write, or one that differs from what it writes
  ([`tangle import`](../importing.md) moves its settings into `tangle.toml`, except oxlint's);
- a repository dependency on `ruff`, `ty`, `@biomejs/biome`, `oxlint` or `oxlint-tsgolint` locked
  at another version than tangle's;
- an `exclude` glob or an exemption that a tool's synced config cannot express, so an editor
  still lints or shows what it covers.

### `external-coverage`

Once any tool is enabled, detected or configured, `external-coverage` reports a source file no
enabled tool covers: a `.rs` file outside every Cargo workspace root, for example. A tool
switched off with a cited reason still counts as covering its files.

Terraform files, Dockerfiles, workflows, shell scripts and kustomizations are judged too. See [Outside linters](outside.md#external-coverage).

## Installs and environment

- **ESLint and tsc** run from `node_modules/.bin`, checked against `package-lock.json` or
  `pnpm-lock.yaml`.
- **rustfmt and clippy** run cargo under the `rust-toolchain.toml` pin.
- **ty** resolves imports from `VIRTUAL_ENV`, else the nearest `.venv` from the project up to
  the root. A project that declares dependencies and has neither is a run error naming
  `uv sync`.

A missing install, or a version the lockfile does not record, is a run error that names the
install command. So is a run that evaluated nothing, or one that exited outside the tool's
documented codes.

A detected ESLint is the exception: a config that does not load, or that matches no file, is one
`eslint/not-evaluated` finding on the config, and the rest of the run goes on. With an
`[external.eslint]` section it ends the run. Not installed always ends it.

## Findings

A finding's id is `<tool>/<check>`: `eslint/no-console`, `tsc/TS2322`, `ruff/F401`,
`biome/lint/suspicious/noDoubleEquals`. It takes exemptions and baseline entries like any
other.

ESLint's warnings are findings too, as under `--max-warnings 0`. `warnings = false` on a root lets
them pass.

A linter's own suppression comments (`eslint-disable`, `oxlint-disable`, `noqa`, `#[allow]` and the rest) are
held to tangle's citation rule. See [Exemptions](../exemptions.md#native-directives).

## The pool

Every job runs in one pool, `--jobs` wide, largest first.

- Ruff and Biome get the workspace's files in chunks, each chunk single-threaded.
- ty runs as one job per root, each on its own threads.
- oxlint runs as one job on its own threads, or as several where the file names outgrow one command
  line.
- ESLint runs with its content-keyed cache in `node_modules/.cache/tangle/` and skips what
  git ignores.
