# Proposal: strict-native-linters

**Date**: 2026-12-14
**Status**: Shipped (2026-12-14) — phase 1 as tangle 1.0.0, phase 2 as 2.0.0, phase 3 as 3.0.0

## Goal

`tangle check` is one tool with one config for the language linters, as it already is for the
outside linters: tangle detects each language in the repository, runs that language's linters at
the strictest coherent setting **tangle** defines, and reads every repository-specific setting
from `tangle.toml`.

- For **Biome, Ruff and ty** (and clippy's options and rustfmt's style), no repository lint-config
  file (`biome.json(c)`, `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `[tool.ty]`, `ty.toml`,
  `clippy.toml`, `.clippy.toml`, `rustfmt.toml`, `.rustfmt.toml`) and none of the tools'
  configuration variables (`RUFF_*`, `TY_*`, `BIOME_*`, `CLIPPY_CONF_DIR`, `CLIPPY_ARGS`) changes
  what a run counts.
- **Editors match CI**: `tangle sync` writes the same configs, carrying tangle's file scope and its
  path-scoped `[[exemptions]]`, into the repository, and `tangle check` reports any drift.
- **tsc and clippy** keep inputs tangle cannot replace without owning the build: `tsconfig.json`'s
  project shape (`include`/`exclude`/`files`/`paths`/`lib`/`types`/module settings), Cargo features,
  `rust-toolchain.toml`, `.cargo/config.toml`, and source `#![allow]` / `#![forbid]` attributes.
  tangle forces their strictness on top, removes `RUSTFLAGS` / `CARGO_ENCODED_RUSTFLAGS` from the
  clippy job, and holds `#![allow]` to the citation rule. The README names these inputs.
- **ESLint** is the one deliberate exception (below).

## Why

Today tangle runs two opposite models side by side
(`.minerva/work/2026-11-29-tangle-conventions-engine/proposal.md`, "Native linters"):

- **Outside linters** (shellcheck, checkov, squawk, …) are pinned by tangle, run hermetically
  from configs tangle writes, at their strictest; a check is turned off only by a cited
  exemption (`2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle`).
- **Native linters** (Biome, ESLint, tsc, Ruff, ty, rustfmt, clippy) run from the repository's
  install, under the repository's own config. Any rule can be switched off or loosened in
  `biome.json` or `pyproject.toml` with no reason and no record (seekless's pipeline sets
  `max-args = 6`, `max-complexity = 12` and per-file ignores; tryanllm's `biome.json` turns
  `noNonNullAssertion` off), and a repository must hand-configure each tool in `tangle.toml`.

The owner wants one tool and one config that does what all the tools and configs do, as seamless
as possible. `2026-12-13-decision-tangle-owns-per-function-cognitive-complexity` already set the
direction: tangle is the single gate, so a convention lives in tangle's config under tangle's
exemption and baseline discipline, not in a second tool's config.

## Approach

One work unit in three phases. Each phase ships a **major** tangle release: its squash commit
carries a `BREAKING CHANGE:` footer (semantic-release, conventionalcommits preset), and the README
"Upgrading to N.0" section ships in the same PR. Each major's release notes say what a consumer
moves into `tangle.toml` and that it runs `tangle sync` after the bump.

### The model (all phases)

For Ruff, ty and Biome in full, and for tsc, clippy and rustfmt in the forced-flags form Phase 2
describes (they run at the repository's version, with no checked-in rule list); ESLint is excluded:

- **tangle owns rule selection, severity and thresholds.** For Ruff, ty and Biome, every stable rule of the pinned version
  is on at error, at the tool's default thresholds, except exclusions tangle lists in code, each
  with a one-line reason of one of five kinds:
  - *contradiction* — Ruff D203 vs D211, D212 vs D213; clippy's `restriction` group, whose lints
    contradict each other by design;
  - *formatter conflict* — Ruff COM812, ISC001 under `ruff format`;
  - *environment ban* — a rule that forbids a whole platform or presumes publishing, such as
    Biome's `noNodejsModules` or clippy's `cargo` group;
  - *duplicate of a tangle rule* — Biome's `noExcessiveCognitiveComplexity` measures what tangle's
    `cognitive-complexity` already holds (Ruff's cyclomatic C901 measures something else and stays);
  - *unstable* — Biome nursery, Ruff preview, clippy `nursery`.

  The README lists every exclusion with its kind, and each phase's PR reviews its list.
- **Rule lists.** Only Biome's is checked in: `scripts/pin-tools.py` records it from the pinned
  release (`catalog/biome-rules.json`, every stable rule; nursery excluded). Ruff 0.17 no longer
  marks stable and preview groups in its source, so its config selects `ALL` with
  `preview = false`, which is the stable set; ty's `[rules]` takes `all = "error"`. A framework's
  Biome rules (its domain) are on when a `package.json` depends on that framework. Tests read the
  Biome list and assert each exclusion's kind.
- **The repository owns facts, and only facts**, written in `tangle.toml` under the tool's
  `[external.<tool>]` section:
  - *formatter style* (`[external.biome.format]`, `[external.ruff.format]`,
    `[external.rustfmt.style]`): indent style and width, line width, quote style — an allowlist of
    the tool's style keys;
  - *rule facts* (`[external.<tool>.rule-options.<rule>]`): only options on a per-tool allowlist
    in code, each admitted because it names repository entities or can only add findings (Biome
    `noReactNativeRawText.skip` names the repository's own text components; Ruff isort
    `known-first-party`; a banned-API list). Thresholds, counts, ignore lists and conventions that
    disable rules (`max-args`, `max-complexity`, `maxAllowedComplexity`, pydocstyle `convention`)
    are not on any allowlist: setting one is a config error naming `[[exemptions]]` and the
    baseline as the ways to live with a finding;
  - versions and targets come from manifests tangle already reads: `requires-python`, the Rust
    edition, `tsconfig.json`.
  Unknown and removed keys (`warnings`; `roots` on Ruff and Biome) are config errors that name the
  "Upgrading" section.
- **Turning a rule off** is a `[[exemptions]]` entry (path glob, cited reason); pending findings go
  in the baseline. Nothing else switches a rule off.
- **One writer, two outputs.** The writer is a pure function of the `[external.<tool>]` table,
  manifest facts, tangle's file scope (its `exclude` list and git-ignore) and, for the synced
  output only, the **valid** `[[exemptions]]` entries (cited, per
  `2026-12-01-decision-permanent-exemptions-cite-a-record-and-must-exempt-something`) whose rule
  belongs to that tool, with a path base:
  - the **run config** compiles the scope into the tool's ignore patterns (Biome `files.includes`
    negations, Ruff `extend-exclude`) and no exemptions, so the tool reports every finding in
    scope and tangle's post-filter applies exemptions exactly as today — an exemption is still
    marked used by the finding it exempts, and an uncited one still exempts nothing;
  - the **synced config** is the same content plus each valid exemption compiled into the tool's
    per-path suppression (Biome `overrides`, Ruff `per-file-ignores`, ty `overrides`), so an
    editor shows what `tangle check` reports after its post-filter. An uncited exemption is never
    compiled, so the editor keeps showing its finding while `check` reports it uncited.
  Exemption path globs are translated from tangle's globset syntax into each tool's dialect. A glob
  the tool cannot express never affects a run (runs carry no exemptions): `tangle sync` reports it
  and leaves that exemption out of the synced file, and `check` reports it as an
  `external-config` finding naming the exemption, so the repository rewrites the glob. Inline `tangle: allow`
  comments cannot be compiled and stay CI-only; tool-native inline directives (`# noqa`,
  `biome-ignore`, …) are seen by editors and CI alike.
- **Hermetic runs.** tangle writes each compiled config to a content-addressed directory under its
  cache (`$TANGLE_CACHE/configs/<sha256>/`, stable across runs so the tools' own caches stay
  valid; paths in it absolute) and passes it explicitly (`ruff --config`, `ty --config-file`,
  `biome --config-path`, `CLIPPY_CONF_DIR`, `rustfmt --config-path`), with the variables named in
  the Goal removed from the job's environment.
- **`tangle sync`** writes the compiled configs into the repository root for editors —
  `biome.jsonc`, `ruff.toml`, `ty.toml`, `clippy.toml`, `rustfmt.toml`, each headed "generated by
  `tangle sync` from tangle.toml; do not edit", paths root-relative. "What `tangle sync` writes"
  always means this root-relative synced form.
- **`external-config` finding** (the migration diagnostic and the drift check), for each **enabled**
  tool tangle owns:
  - a lint-config file of that tool whose content differs from what `tangle sync` writes, or that
    `tangle sync` would not write at all (a hand-written `biome.json` beside the synced
    `biome.jsonc`, a nested package `biome.json`, a `[tool.ruff]` / `[tool.ty]` table in any
    `pyproject.toml`, a `ty.toml` outside the root) — one finding per file, naming what to move into `tangle.toml`,
    `tangle sync`, and the "Upgrading" section;
  - a repository dependency on the tool (`@biomejs/biome` in a `package.json`, `ruff` / `ty` in a
    `pyproject.toml`) that its lockfile pins at a version other than tangle's catalog, which would
    make editors and scripts disagree with `tangle check`.
  After a tangle bump that changes a pinned tool or its rule list, the synced files drift by
  design; the fix is `tangle sync`, which the release notes say.
- **Files come from the workspace.** Ruff and Biome lint the workspace's own file list.
- **Pool.** Ruff and Biome run as single-threaded file chunks in the shared pool (Biome has no
  `--threads`; `RAYON_NUM_THREADS=1` caps it); ty runs as one job on its own threads. Chosen by
  measurement (`2026-12-14-decision-owned-linters-run-in-hermetic-file-chunks`).
- **Editors** point their Biome / Ruff / ty extensions at the cached binary `tangle tools list`
  prints; the README shows how.
- **Inline directives** stay held to the citation rule, unchanged.
- **ESLint stays repository-owned**: its rules come from npm plugins, so tangle cannot pin or own
  its rule set. It keeps today's behaviour, is never auto-enabled, and `external-config` does not
  read its config. The README names it as the one bring-your-own-config tool.

### Phase 1 — tangle owns Ruff, ty and Biome (tangle 1.0.0)

- Ruff, ty and Biome move into the catalog (`scripts/pin-tools.py`): upstream release binaries for
  the four platforms (Ruff 0.17.x, ty 1.4.x, Biome 2.6.x at implementation time), Ruff and ty
  checked against upstream's `.sha256` files, Biome measured (it publishes none). They are
  fetched, cached and re-hashed like every outside tool; the `install::node` / `install::python`
  lookups for them are removed.
- Rule lists, writers, allowlists and exclusion lists for the three; compiled scope and
  exemptions; hermetic runs; `tangle sync` and `external-config` for their files and dependencies;
  the pool decision.
- ty reads the project's environment for third-party imports: tangle passes `--python` with
  `VIRTUAL_ENV` when it is set, otherwise the nearest `.venv` found from the project directory up to
  the repository root (a uv workspace keeps one at its root). A project whose `pyproject.toml`
  declares third-party dependencies (`[project].dependencies`, `[project.optional-dependencies]`,
  `[dependency-groups]` or `[tool.poetry.dependencies]` non-empty, or a `requirements*.txt` beside
  it) and has neither is a run error naming `uv sync`; one that
  declares none runs without an environment.
- Biome nested configs: whether Biome 2 still applies a nested package `biome.json` under
  `--config-path` is measured first in Phase 1. Either way a nested one is an `external-config`
  finding, so a repository cannot pass `check` while keeping one; if Biome applies it, that finding
  is the only guard (no file hiding), and the README states which.
- `[external.ruff]` and `[external.biome]` lose `roots` (they lint the workspace's files);
  `[external.ty]` keeps `roots` (its projects); all three gain the fact tables and lose `warnings`.
- README: the model, exclusion lists, fact allowlists, `tangle sync`, editor setup, "Upgrading to
  1.0".
- Size guard: Phase 1 is the largest PR. If it outgrows review, `tangle sync` and
  `external-config`'s dependency-version check may split into a follow-up PR within the phase;
  the file-drift part of `external-config` may not, because 1.0 must tell a consumer which configs
  stopped counting.

### Phase 2 — strict tsc, clippy and rustfmt (tangle 2.0.0)

tsc and clippy must run at the repository's own version (tsc must match the `typescript` the build
uses; clippy is tied to `rust-toolchain.toml`), so they keep today's install lookup and lockfile
check. tangle imposes strictness on top:

- **tsc**, after `-p`, which override the same keys in `tsconfig.json`: every strict-family flag
  passed explicitly (`--strict --noImplicitAny --strictNullChecks --strictFunctionTypes
  --strictBindCallApply --strictPropertyInitialization --strictBuiltinIteratorReturn --noImplicitThis
  --useUnknownInCatchVariables --alwaysStrict`, so a `tsconfig.json` that sets one member false is
  still overridden), plus `--noUncheckedIndexedAccess --exactOptionalPropertyTypes
  --noImplicitOverride --noImplicitReturns --noFallthroughCasesInSwitch
  --noPropertyAccessFromIndexSignature --noUnusedLocals --noUnusedParameters
  --allowUnreachableCode false --allowUnusedLabels false --forceConsistentCasingInFileNames`. A flag
  the repository's TypeScript version does not know is a run error naming the minimum version.
  Flags that change emit or module semantics are not forced.
- **clippy**: `cargo clippy --workspace --all-targets --keep-going -- -W clippy::all -W
  clippy::pedantic -W warnings`. Flags after `--` override a `[lints]` table in `Cargo.toml` (a
  `forbid` there or in source only makes it stricter). Every warning is a finding, so the groups
  run as warnings: under `-D warnings` a crate whose lints fail stops its dependents from being
  checked (`2026-12-14-bug-denied-clippy-lints-leave-dependent-crates-unchecked`), and the
  trailing `-W warnings` neutralizes a `.cargo/config.toml` `-D warnings`. A build that fails
  without a compile error (a build script, a proc macro) is a run error. `CLIPPY_CONF_DIR` points
  at tangle's `clippy.toml` holding only allowlisted facts (thresholds stay at clippy's defaults);
  `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS` and `CLIPPY_*` are removed from
  the job. clippy and rustfmt have no per-path config, so their `[[exemptions]]` stay CI-only
  (never reported as inexpressible), as does tangle's `exclude` for them.
- **rustfmt**: `cargo fmt -- --config-path <dir>` from `[external.rustfmt.style]`; the edition
  comes from `Cargo.toml`.
- `tangle sync` / `external-config` cover `clippy.toml` and `rustfmt.toml`.
- tangle adopts this on itself: its `rustfmt.toml` becomes `[external.rustfmt.style]` plus a synced
  file, and clippy pedantic's 400 warnings are held in `tangle-baseline.json`. Pedantic lints
  change between clippy releases, so tangle pins its toolchain in `rust-toolchain.toml`
  (`2026-12-14-decision-tangle-pins-rust-so-its-pedantic-baseline-holds`).
- The tsc install lookup takes the nearest `node_modules` holding both the shim and the package
  (`2026-12-14-bug-pnpm-writes-bin-shims-where-the-package-is-not-installed`).
- README "Upgrading to 2.0".

### Phase 3 — language detection (tangle 3.0.0)

- Without an `[external.<tool>]` section, tangle enables each language's tools from what it finds
  (`detect::resolve`, applied wherever the config is read: `check`, `baseline`, `sync`,
  `tools fetch`):
  - **Rust** (`.rs` files) → clippy (`--workspace`) and rustfmt per Cargo workspace root: a
    `Cargo.toml` with `[workspace]`, a package outside every workspace, or one its workspace
    excludes. A package inside a workspace that neither lists nor excludes it is skipped; cargo
    refuses to build it there.
  - **Python** (`.py`/`.pyi`) → Ruff over every Python file; ty per `pyproject.toml` project that
    holds Python files of its own, or the root when none does.
  - **TypeScript/JavaScript** (`.ts`/`.tsx`/`.mts`/`.cts`/`.js`/`.jsx`/`.mjs`/`.cjs`) → Biome over
    every such file; tsc per `tsconfig.json` under a `package.json` that declares `typescript`.
    A solution-style tsconfig (read as JSONC: `"files": []` and no `include`) gives way to the
    projects its `references` name.
- An `[external.<tool>]` section supplies facts; `roots` (`projects` for tsc) replaces the detected
  roots. A section without them, for a language the repository does not have, runs nothing. A
  detected tool is switched off only with `enabled = false` plus a `reason` held to the citation
  rule. An uncited switch is a `suppression-uncited` finding at the section, and the tool still
  runs.
- `external-coverage` runs whenever any tool is enabled, detected or configured, and extends to
  source files. A source file is covered when an enabled tool for its language is scoped to it,
  or when that tool was switched off with a cited reason. Terraform, Dockerfiles, workflows and
  shell are judged only when `tangle.toml` has an `[external]` section, as before.
- `external-config` applies to every detected tool tangle owns. `tangle tools fetch` fetches the
  detected catalog tools; `tangle tools list` already lists the whole catalog.
- A host that embeds tangle for its own rules runs `tangle check --only
  graph,unused,shape,declarative`, which detects nothing: the Qlty plugin does
  (`2026-12-14-decision-an-embedding-host-runs-tangle-without-its-language-linters`). There is no
  `--no-detect` flag.
- tangle adopts detection on itself:
  - its `tangle.toml` drops `[external.clippy]` and keeps `[external.rustfmt.style]` as a fact;
  - `.minerva/work/**` joins `exclude`, since work-unit scripts are frozen records;
  - its own Python and JavaScript findings are baselined (312);
  - the synced `ruff.toml`, `ty.toml` and `biome.jsonc` are committed.
- README: the detection table, switching off, coverage scope, and "Upgrading to 3.0".

### Non-goals

- A language server and `tangle fix`.
- Replacing or owning ESLint.
- Reimplementing any lint rule inside tangle.
- Owning `tsconfig.json`'s project shape or the Cargo build configuration.

## Success criteria

- `cargo test --workspace` passes and tangle's CI (`tangle check .` on itself) is green on each
  phase's PR; each phase's merge cuts the next major release with every asset.
- Catalog: `tangle tools fetch ruff ty biome` verifies each download; a tampered cached Ruff, ty or
  Biome binary fails `tangle tools verify` and `tangle check`. `python3 scripts/pin-tools.py
  --check` passes.
- Profile: for Ruff, ty and Biome, a unit test asserts the written config turns on every rule in
  the checked-in stable rule list except the exclusions, and that every exclusion has one of the
  five kinds; a fixture with a known-bad file per tool is flagged.
- Facts: a fixture sets formatter style and one allowlisted rule option per tool in `tangle.toml`,
  and the tool's output changes accordingly; a non-allowlisted option (a threshold such as Ruff
  `max-args`), a `level`, or a removed key (`warnings`) is a config error.
- Hermetic (per phase, for that phase's tools): a fixture repository whose lint-config files —
  Phase 1: root `biome.json`, a nested package `biome.json` (if Biome applies nested configs under
  `--config-path`, this one need only produce its `external-config` finding), `pyproject.toml [tool.ruff]`,
  `[tool.ty]`, `ty.toml`; Phase 2: `clippy.toml`, `rustfmt.toml` — each turn a flagged rule off or
  change style still gets the finding, plus one `external-config` finding per file; setting the
  phase's variables (Phase 1: `RUFF_*` / `BIOME_*` / `TY_*`; Phase 2: `CLIPPY_ARGS` /
  `RUSTFLAGS`) changes nothing.
- Sync parity: a fixture with a path in tangle's `exclude`, a git-ignored file, a valid
  path-scoped `[[exemptions]]` entry per tool, one uncited exemption, and one exemption whose glob a tool cannot
  express; after `tangle sync`,
  `external-config` reports nothing, and the Biome and Ruff binaries run directly on the synced
  files (as an editor does) report exactly the findings `tangle check` reports for those tools —
  the excluded, ignored and validly exempted ones in neither, the uncited one's finding in both
  (plus its `suppression-uncited` in `check`); each valid exemption is still counted used (no
  `suppression-unused`), and the inexpressible one yields its `external-config` finding. A unit test
  translates every glob form tangle's exemptions accept (`**`, `*`, `?`, `[...]`, `{a,b}`, a
  directory prefix, a leading `./`) into each tool's dialect or reports it inexpressible.
- Environment: a ty fixture project that declares a dependency and has no `.venv` is a run error
  naming `uv sync`; a uv workspace member with the `.venv` at the workspace root runs.
- Config errors: a removed key (`warnings`, `roots` on Ruff/Biome) names the "Upgrading" section.
- Dependency skew: a fixture whose `package-lock.json` pins `@biomejs/biome` at a version other
  than the catalog's gets an `external-config` finding.
- tsc and clippy: fixtures whose `tsconfig.json` sets `"strict": false` and, separately,
  `"strict": true, "strictNullChecks": false` each still get the strict-mode finding; a fixture
  with `[lints.clippy] pedantic = "allow"` in `Cargo.toml` still gets a pedantic finding.
- Detection: a fixture with Rust, Python and TypeScript files and a `tangle.toml` with no
  `[external]` section runs clippy, rustfmt, Ruff, ty, Biome and tsc; removing a language's files
  stops its tools; a disabled tool without a cited reason is a `suppression-uncited` finding and
  with one covers its files; an uncovered source file (a `.rs` outside every Cargo workspace) is an
  `external-coverage` finding.
- Adoption (per phase, for the tools that phase changes): on scratch copies of tryanllm, seekless
  and lorestrom, every setting in their existing `biome.json`, `[tool.ruff]`, `clippy.toml` and
  `rustfmt.toml` is mapped to an allowlisted fact in `tangle.toml`, a cited `[[exemptions]]` entry,
  a baseline entry, or is listed as a dropped loosening; the port needs nothing but `tangle.toml`
  edits, `tangle sync` and deleting the old files; afterwards `tangle check` completes without a
  run error and `external-config` is clean; the mapping and the per-tool finding, exemption and
  baseline counts are recorded in a `reference` knowledge entry. In Phase 3, adoption means no
  `[external]` roots for the native tools: fact-only sections stay, and tsc `projects` stays where
  the repository's typecheck differs from filename detection (seekless; see
  `2026-12-14-reference-language-detection-adoption-in-tryanllm-seekless-lorestrom`).
- Performance (per phase): on the seekless scratch copy, a warm `tangle check` with the same tools
  enabled is within 15% of the warm time measured just before that phase (the pre-unit time is
  re-measured first; 26.0 s was recorded in
  `2026-12-04-reference-what-adopting-tangle-leaves-in-each-consumer-repo`). If a phase misses the
  bound, the pool or thread setting is adjusted and re-measured before shipping. Phase 3 compares
  the detected run against an explicit `[external]` config that enables exactly the tools and
  roots detection chose.
- README documents the model, the exclusion lists, the fact allowlists, `tangle sync` and editor
  setup, detection, the tsc/clippy repository-owned inputs, and an "Upgrading" section per major.

## Phases

1. **Ruff, ty and Biome owned by tangle** — catalog pins and rule lists, compiled configs,
   allowlists, hermetic runs, `tangle sync` and `external-config` for their files and
   dependencies, pool decision, ty environment, README with "Upgrading to 1.0". Its criteria, each
   for Ruff, ty and Biome only: CI and release, catalog, profile, facts, hermetic (Phase 1 part),
   sync parity, environment, config errors, dependency skew, adoption and performance.
2. **Strict tsc, clippy and rustfmt** — forced flags, tangle-written `clippy.toml` / rustfmt
   config, sync and drift for them, tangle adopting it on itself, "Upgrading to 2.0". Its
   criteria, each for tsc, clippy and rustfmt only: CI and release, hermetic (Phase 2 part), facts,
   sync parity for `clippy.toml` and `rustfmt.toml`, tsc and clippy, adoption and performance.
3. **Language detection** — zero-config enablement, `enabled = false` with a cited reason, source
   coverage, tangle adopting detection on itself, "Upgrading to 3.0". Its criteria: CI and
   release, detection, adoption with no `[external]` roots for the native tools (sections that
   carry only facts stay; tsc `projects` stays where the repository's typecheck differs from
   filename detection, its project shape being a non-goal), performance.

## Open Questions

- Whether Biome plus tangle's own rules can replace ESLint in seekless and lorestrom (decides
  whether ESLint stays the exception) — measured separately, not decided here.
