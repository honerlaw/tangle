# Install

Every release is hosted on the repository's
[GitHub releases](https://github.com/honerlaw/tangle/releases), nowhere else: no npm or PyPI
registry, no account, no token. Pin tangle by version and checksum through a lockfile the
repository already trusts.

The snippets below write `<version>` where a release number goes. The
[latest release](https://github.com/honerlaw/tangle/releases/latest) names the current one, and
the README's [Install section](https://github.com/honerlaw/tangle#install) always carries the
same snippets with the latest version filled in.

## npm and pnpm

`package-lock.json` records the URL and its sha512:

```sh
npm install --save-dev https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw-tangle-<version>.tgz
```

The package's optional dependencies name one platform package per OS and CPU
(`@onerlaw/tangle-<os>-<cpu>`) by its release URL, so npm installs only the matching binary
and no install script runs. Without a lockfile, the first install downloads all four platform
packages to read their manifests; `npm ci` from a lockfile installs only the matching one.

## Python (uv)

Add the wheels to `pyproject.toml`. `uv.lock` records each one's sha256, and uv installs the
one matching the machine:

```toml
[dependency-groups]
dev = [
  "onerlaw-tangle @ https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw_tangle-<version>-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.musllinux_1_1_x86_64.whl ; sys_platform == 'linux' and platform_machine == 'x86_64'",
  "onerlaw-tangle @ https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw_tangle-<version>-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64.whl ; sys_platform == 'linux' and platform_machine == 'aarch64'",
  "onerlaw-tangle @ https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw_tangle-<version>-py3-none-macosx_10_12_x86_64.whl ; sys_platform == 'darwin' and platform_machine == 'x86_64'",
  "onerlaw-tangle @ https://github.com/honerlaw/tangle/releases/download/v<version>/onerlaw_tangle-<version>-py3-none-macosx_11_0_arm64.whl ; sys_platform == 'darwin' and platform_machine == 'arm64'",
]
```

pip 25.1 and later installs the group with `pip install --group dev`, but without a lockfile:
add `#sha256=<hash>` (from the release's `SHA256SUMS`) to each URL to pin it.

A TypeScript-only repository never needs Python, and a Python repository never needs Node.

## Rust

```sh
cargo install --git https://github.com/honerlaw/tangle --tag v<version> tangle-cli
```

## What a release carries

- `tangle-<target>.tar.gz` per platform, which the [Qlty plugin](qlty.md) downloads;
- the npm root package and one npm package per platform;
- one Python wheel per platform;
- `SHA256SUMS` over all of them.

Prebuilt platforms: Linux x86_64 and arm64 (static), macOS x86_64 and arm64. npm, pnpm and uv
are the tested consumers.

Dependabot does not bump URL dependencies: upgrading means changing the version in the URLs.
[Upgrading](upgrading.md) lists what each major and minor release asks of a repository.

## What tangle needs at run time

tangle itself is one binary. A run also needs the tools it is asked to run:

- **Ruff, ty, Biome and the outside linters** are fetched by tangle into its cache on first
  use, at the versions the release pins. `tangle tools fetch` fetches them ahead of time. See
  [Outside linters](linters/outside.md).
- **ESLint and tsc** run from the repository's `node_modules`; **rustfmt and clippy** run from
  the repository's Rust toolchain. See [Native linters](linters/native.md).
- **checkov** is installed with `uv`, so it needs `uv` on `PATH`.

## License

tangle's own source code is released under the
[MIT License](https://github.com/honerlaw/tangle/blob/main/LICENSE). The prebuilt binaries also
contain third-party code under its own licenses, and the linters tangle fetches or runs are
separate programs under theirs. The README's
[License section](https://github.com/honerlaw/tangle#license) says what each package carries.
