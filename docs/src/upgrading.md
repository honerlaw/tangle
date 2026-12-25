# Upgrading

Releases follow semantic versioning: a major release changes what a repository must do. Each
section below is the list of steps for a repository moving onto that release.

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
   and run `tangle sync`.
4. Run `tangle check`, fix what the stricter rules find, and `tangle baseline` the rest.

## Upgrading the pin

Upgrade tangle like any other npm or PyPI dev dependency ([Install](install.md)). A repository
that installed it by GitHub release URL first moves to the registry, which takes a specific command
([Installs by release URL](install.md#installs-by-release-url)). Under Qlty, change the version in
`.qlty/qlty.toml` ([Qlty plugin](qlty.md)).
