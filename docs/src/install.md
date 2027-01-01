# Install

tangle is published to npm and PyPI. Add it to a repository as a dev dependency, so the lockfile
pins its version and checksum and CI runs the same one.

## npm and pnpm

```sh
npm install --save-dev @onerlaw/tangle      # or: pnpm add --save-dev @onerlaw/tangle
npx tangle check
```

The package's optional dependencies name one platform package per OS and CPU
(`@onerlaw/tangle-<os>-<cpu>`), so npm installs only the matching binary and no install script
runs. Installing with `--omit=optional` leaves the binary out, and `tangle` then says so.

## Python

```sh
uv add --dev onerlaw-tangle
uv run tangle check
```

With pip: `pip install onerlaw-tangle`. Each wheel holds the binary for one platform.

A TypeScript-only repository never needs Python, and a Python repository never needs Node.

## Any other repository

`uvx` runs tangle without adding a manifest. Name a version to pin it:

```sh
uvx --from onerlaw-tangle==<version> tangle check
```

## Rust

```sh
cargo install --git https://github.com/honerlaw/tangle --tag v<version> tangle-cli
```

`<version>` is a release number; the
[latest release](https://github.com/honerlaw/tangle/releases/latest) names the current one.

## Prebuilt binaries

Prebuilt platforms: Linux x86_64 and arm64 (static), macOS x86_64 and arm64. Each release's
binaries are also on its [GitHub release](https://github.com/honerlaw/tangle/releases) as
`tangle-<target>.tar.gz`, which the [Qlty plugin](qlty.md) downloads, with a `SHA256SUMS` over
them.

## Installs by release URL

Releases up to v3.1.1 were hosted only on GitHub, with their npm packages and wheels as release
assets. Those assets stay, so a lockfile that pins their URLs keeps installing. Later releases
carry no such assets, so upgrading means moving to the registry once:

- **npm and pnpm**: `npm install --save-dev @onerlaw/tangle@latest` or
  `pnpm add --save-dev @onerlaw/tangle@latest`. Without `@latest`, both keep the URL already in
  `package.json` and report success.
- **uv**: delete the `onerlaw-tangle @ https://…` lines from `pyproject.toml`, and any
  `onerlaw-tangle` entry under `[tool.uv.sources]`, then run `uv add --dev onerlaw-tangle`. With
  either still there, uv keeps installing from the URL.

Dependabot and Renovate can then propose new versions.
[Upgrading](upgrading.md) lists what each major and minor release asks of a repository.

## What tangle needs at run time

tangle itself is one binary. A run also needs the tools it is asked to run:

- **Ruff, ty, Biome, oxlint and the outside linters** are fetched by tangle into its cache on first
  use, at the versions the release pins. `tangle tools fetch` fetches them ahead of time. See
  [Outside linters](linters/outside.md).
- **ESLint and tsc** run from the repository's `node_modules`; **rustfmt and clippy** run from
  the repository's Rust toolchain. See [Native linters](linters/native.md).
- **checkov** is installed with `uv`, so a repository with a workflow, Dockerfile, Terraform file
  or kustomization needs `uv` on `PATH`, unless it switches checkov off.

## License

tangle's own source code is released under the
[MIT License](https://github.com/honerlaw/tangle/blob/main/LICENSE). The prebuilt binaries also
contain third-party code under its own licenses, and the linters tangle fetches or runs are
separate programs under theirs. The README's
[License section](https://github.com/honerlaw/tangle#license) says what each package carries.
