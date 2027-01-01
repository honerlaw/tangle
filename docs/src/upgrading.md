# Upgrading

Releases follow semantic versioning: a major release changes what a repository must do. Each
section below is the list of steps for a repository moving onto that release.

## To 7.1

7.1 accepts three things Expo Router apps, and other framework apps, need
([What a framework requires](linters/native.md#what-a-framework-requires)): Biome's
`noDefaultExport` is off in the files a framework or tool loads, a `process.env.EXPO_PUBLIC_*`
read in an Expo package passes `noProcessEnv` and `noProcessGlobal`, and `expo-system-ui` counts
as used when `app.json` sets a key that needs it ([Unused dependencies](rules/unused-code.md#unused-dependencies)).

1. Run `tangle sync` if the synced configs are committed. Every `biome.jsonc` gains overrides (one
   for tool configs, one per package with framework files), so until then `biome.jsonc` is an
   `external-config` finding, with or without a framework.
2. Remove the `[[exemptions]]` entries that covered these findings: each now exempts nothing and
   is a `suppression-unused` finding. A `biome-ignore` comment for them can go too.
3. Run `tangle baseline --lower` once if the baseline holds them: those entries are stale.

## To 7.0

7.0 adds four React Native accessibility rules, the `a11y` family
([React Native accessibility](rules/react-native-a11y.md)). They run without configuration.

1. Run `tangle check`. Expect `a11y-pressable-role-or-label`, `a11y-valid-role`,
   `a11y-image-description` and `a11y-text-input-label` findings. They come only from elements
   bound to `react-native` in each file, so a repository with no React Native code sees none.
   Fix them, or `tangle baseline` the rest.
2. Two of the rules are policy, not fact. A bare `<Image>` is reported although a screen reader
   skips it: write a description or a decorative mark (`accessible={false}`). A text input with
   only a `placeholder` is reported: give it `accessibilityLabel` or `aria-label`.
3. An app built on its own components, or on a library such as Tamagui, can name them in
   `components` under any of the four rules. Name only components that set no role or label of
   their own: Tamagui's `Button` sets `role="button"` itself, so naming it as a pressable reports
   every use.
4. Test files are left out by default. A `[rules.<a11y rule>]` section with its own `exclude`
   replaces that default.
5. Under Qlty the plugin now runs `tangle check --only graph,unused,shape,a11y,declarative`, so
   the new findings appear there too. A Qlty setup that pins tangle below 7.0 keeps the older
   plugin command; the plugin and tangle move to 7.0 together.

## To 6.0

6.0 adds type-aware TypeScript rules, run by `oxlint`
([Type-aware TypeScript rules](linters/native.md#type-aware-typescript-rules)). Nothing changes for a repository with no
tsc project on TypeScript 6 or later.

1. **If the repository runs its own oxlint, decide before `tangle sync`,** which overwrites
   `.oxlintrc.json`. To keep it, set `enabled = false` in `[external.oxlint]` with a `reason` that
   cites a record. Otherwise delete its config, and remove `oxlint` and `oxlint-tsgolint` from the
   dependencies or pin tangle's versions: each is an `external-config` finding. `tangle import` does
   not read oxlint configs.
2. Install the repository's dependencies, then run `tangle check`. Expect `oxlint/typescript/…`
   findings. Fix them, or `tangle baseline` the rest.
3. If a repository ran typescript-eslint for its type-aware rules, those can go from its ESLint
   config.
4. `oxlint-disable` comments must cite a record, as `eslint-disable` comments do. So must a
   suppression on a line of its own inside a block comment, ESLint's, Biome's and tsc's included,
   which earlier versions missed.
5. Run `tangle sync` if the synced configs are committed: it also writes `.oxlintrc.json`.
6. tangle fetches two more binaries. In CI, `tangle tools fetch` covers them.

## To 5.0

5.0 turns every rule on at a strict default: a repository with no `[rules]` section now runs the
[file-shape](rules/file-shape.md) and [unused-code](rules/unused-code.md) rules, and ESLint where it has a flat config.

1. Run `tangle check`. Expect findings from `one-export` (one exported function per file),
   `file-length` (200 lines of code), `copied-code`, `cognitive-complexity`, `unused-file`,
   `unused-export`, `unused-dependency` and `undeclared-dependency`. Fix them, set a limit or
   `entries` in `tangle.toml`, or `tangle baseline` the rest: the baseline then only shrinks.
2. `severity = "off"`, `"warning"` or `"note"` in a `[rules.<id>]` section needs a `reason` that
   cites a record. Until it has one the rule runs at `error`, with a `suppression-uncited` finding.
3. A `[rules.<id>]` section keeps its keys, and a key it leaves out takes the new default.
   `one-export` without `exclude` now skips `**/index.*`, and `copied-code` without `exclude` skips
   tests: write `exclude = []` to judge them. A section whose `paths` selects only files a default
   leaves out (`copied-code` over `tests`) is an error until it does.
4. tangle now finds tool configs, framework routes, `scripts/`, workers and what Dockerfiles run
   itself, so most `entries` can go. Files under `.minerva/` are no longer judged, and neither are
   `.rs` files under `tests/` that no crate declares.
5. What is no longer reported leaves stale baseline entries and unused exemptions behind. Run
   `tangle baseline --lower`, delete the exemptions `suppression-unused` names, then run
   `tangle baseline` for the new findings.
6. ESLint runs without a section where a flat config and a declared `eslint` exist, so install the
   repository's dependencies before `tangle check`. Its warnings are findings; `warnings = false` on
   a root in `[external.eslint]` lets them pass. Its `eslint-disable` comments must cite a record.
   To keep it out, use `enabled = false` with a cited reason.
7. The Qlty plugin runs the file-shape and unused-code rules, so they report there too.

## To 4.0

4.0 detects the outside linters: a repository with no section for one now runs it on the files
it lints ([Detection](linters/outside.md#detection)).

1. Run `tangle check`. Workflows, shell scripts, Dockerfiles, Terraform, kustomizations and
   lockfiles that no section covered now report findings, and `trufflehog` looks for secrets in
   every repository. Fix them, `tangle baseline` the rest, or switch a tool off with
   `enabled = false` and a `reason` that cites a record.
2. **`osv-scanner` sends the package names and versions in your lockfiles to osv.dev.** Switch it
   off before the first run if they must not leave your network.
3. Each detected tool is fetched on first use, and `checkov` needs `uv` on `PATH`. In CI, cache
   tangle's cache directory and install `uv`. `tangle tools fetch` and `tangle tools verify`
   without names now cover the detected tools too.
4. A repository with a kustomization, or `.sql` files under a `migrations` directory, gets an
   `external-coverage` finding asking for `kubernetes-version` in `[external.kubeconform]` or
   `assume-in-transaction` in `[external.squawk]`. Add it, or switch the tool off.
5. `external-coverage` now judges Dockerfiles, Terraform, workflows, shell scripts and
   kustomizations with no `[external]` section, orphan manifests included.
6. A kustomization that does not build is a `kustomize/build` finding, and the Kubernetes linters
   wait until it is fixed or excluded.
7. An empty section that only turned a tool on (`[external.actionlint]`) can go. It may also stay:
   with it, input the tool cannot evaluate ends the run instead of being a finding.

## To 3.1

3.1 adds [`tangle format`](linters/formatting.md) and turns Biome's `useLiteralKeys` off
wherever tsc runs. Where tsc runs:

1. A baseline holding `biome/lint/complexity/useLiteralKeys` entries reports them as stale: run
   `tangle baseline --lower` once.
2. An `[[exemptions]]` entry or inline `tangle: allow` for that rule now exempts nothing and is
   a `suppression-unused` finding: remove it.

Code that destructured an object to get past both rules
(`const { DATABASE_URL: url } = process.env`) can read `env["KEY"]` again.

## To 3.0

3.0 detects languages: a repository with no `[external]` section for a language now runs that
language's linters.

1. Run `tangle check`. A language that had no section now reports Ruff, ty, Biome, tsc, clippy
   or rustfmt findings. Fix them, `tangle baseline` the rest, or switch a tool off with
   `enabled = false` and a cited `reason`.
2. An empty section that only turned a tool on (`[external.clippy]`) can go. A section with
   facts or roots stays.
3. Run `tangle sync`: a detected tool tangle owns gets its synced config, as a configured one
   did.
4. `tangle check` now needs each detected tool's install: cargo with clippy and rustfmt for
   Rust, TypeScript in `node_modules` for tsc. `tangle tools fetch` fetches the detected Ruff,
   ty and Biome.
5. `external-coverage` now runs whenever a tool is enabled, detected or configured, for source
   files: a `.rs` file outside every Cargo workspace root is a finding. Dockerfiles, Terraform,
   workflows and shell scripts are judged as before, only with an `[external]` section.
6. Under Qlty the plugin runs `tangle check --only graph,unused,shape,declarative`: Qlty runs
   the language linters through its own plugins, so tangle runs only its own rules there, even
   in a repository with `[external]` sections.

## To 2.0

2.0 makes tsc, clippy and rustfmt strict by tangle and gives rustfmt and clippy the config
tangle writes.

1. Move rustfmt's style from `rustfmt.toml` into `[external.rustfmt.style]` (the edition comes
   from `Cargo.toml`; unstable options have no place), and the `clippy.toml` keys the
   allowlist takes into `[external.clippy.rule-options]`. A threshold has no place: fix its
   findings, or accept them with `tangle baseline`.
2. Delete `clippy.toml`, `.clippy.toml`, `rustfmt.toml` and `.rustfmt.toml`, and run
   `tangle sync`.
3. Upgrade a TypeScript older than 5.6.
4. Run `tangle check`: tsc's strict flags and clippy's `pedantic` group report more. Fix what
   they find, and `tangle baseline` the rest. Pedantic lints change between clippy releases,
   so pin the toolchain in `rust-toolchain.toml`: a Rust upgrade is then a change of its own
   that re-baselines.

## To 1.0

1.0 moves Ruff, ty and Biome from the repository's install to tangle's catalog and config.

1. Move what each tool config says into `tangle.toml`: formatter style into `format`, the
   options `rule-options` accepts, and every rule turned off for some files into a cited
   `[[exemptions]]` entry (`rule = "ruff/T201"`, `path = "scripts/**"`). A rule turned off
   everywhere has no place: fix its findings, or accept them with `tangle baseline`.
2. Remove keys 1.0 rejects: `roots` on `[external.ruff]` and `[external.biome]` (they lint
   every file in the workspace), `warnings` on all three, and Ruff's `format = true`
   (`ruff format --check` always runs).
3. Delete `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `[tool.ty]`, `ty.toml` and
   `biome.json(c)`, drop `ruff`, `ty` and `@biomejs/biome` from the repository's dependencies,
   and run `tangle sync`. Since 5.1, [`tangle import`](importing.md) does the moving.
4. Run `tangle check`, fix what the stricter rules find, and `tangle baseline` the rest.

## Upgrading the pin

Upgrade tangle like any other npm or PyPI dev dependency ([Install](install.md)). A repository
that installed it by GitHub release URL first moves to the registry, which takes a specific command
([Installs by release URL](install.md#installs-by-release-url)). Under Qlty, change the version in
`.qlty/qlty.toml` ([Qlty plugin](qlty.md)).
