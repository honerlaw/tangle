# Proposal: semantic-release

**Date**: 2026-12-05
**Status**: Shipped (2026-12-05)

## Goal

Every merge to `main` that carries a releasable conventional commit (`feat`, `fix`, `perf`, `revert`, or a breaking change) cuts a tangle release automatically:
- semantic-release (https://semantic-release.org/) picks the version, commits the version bump and pushes the `v*` tag;
- the same workflow run builds that tag and publishes every package as an asset of its GitHub release, the only place tangle is hosted. Repositories install it by URL and pin it by checksum in their npm, pnpm or uv lockfile.

A merge with no releasable commit (`ci`, `docs`, `chore`, …) releases nothing. A pull-request check holds titles and commit subjects to Conventional Commits, so the version is derivable from every commit that passes it. The check is advisory until made a required check, and a commit that skips it releases nothing rather than the wrong version.

## Why

- Today a release is a hand-made tag that must match a hand-bumped `Cargo.toml` version. The only release, v0.1.0, predates all four conventions-engine phases, and nobody has cut one since.
- Repositories pin tangle by version and checksum, so new work only reaches them through a release.
- The user asked for semantic-release by name, cutting versions "on merge to main or nightly or something".

- Mid-ship the user asked to host releases on GitHub instead of npm and PyPI, "so I can keep everything rather contained to the repo" (see `replan.md`).

## Approach

### Release workflow (`.github/workflows/release.yml`)

The file name stays, because the README, `tools/release/` and the bump commits' history name it.

- **Triggers.**
  - `push` to `main`.
  - `workflow_dispatch` with an optional `tag` input. With a tag, the release job skips semantic-release: a `given` step checks that the tag exists and matches `v<semver>`, then hands it downstream. This finishes a half-published release. Without a tag, the job runs semantic-release as a push would.
  - The `v*` tag trigger is gone, because tags pushed with `GITHUB_TOKEN` start no workflow. The downstream jobs therefore run in the same workflow.
  - **Concurrency:** runs are never cancelled. Pushes to main share one group, and GitHub keeps one pending run, so a third push replaces the second's pending run (harmless, since a run releases every commit since the last tag). Each tag dispatch gets its own group, so a merge cannot cancel it.
- **`release` job** (`contents: write`):
  - checkout with `fetch-depth: 0` and `persist-credentials: false` (semantic-release pushes with `GITHUB_TOKEN` itself);
  - SHA-pinned `actions/setup-node`, Node 24, `package-manager-cache: false`;
  - `npm ci --ignore-scripts --prefix tools/release`;
  - `tools/release/node_modules/.bin/semantic-release`.

  The job's output `tag` comes from the dispatch or from semantic-release's `$GITHUB_OUTPUT`, and is empty when nothing was released. semantic-release is pinned at 25.0.9 rather than 26, which needs Node ≥ 26.13.
- **`.releaserc.json`** sets `branches: ["main"]` and `tagFormat: "v${version}"`, with these plugins in order:
  1. `@semantic-release/commit-analyzer`, conventionalcommits preset:
     - feat → minor;
     - fix, perf → patch;
     - revert → patch, through an explicit `releaseRules` entry. The default revert rule fires only on a body carrying `This reverts commit <sha>.`;
     - `!` or `BREAKING CHANGE` → major, which is 1.0.0 on 0.x.
  2. `@semantic-release/exec`:
     - `prepareCmd` runs `python3 scripts/set-version.py ${nextRelease.version}`;
     - `publishCmd` writes `version` and `tag` to `$GITHUB_OUTPUT`.
  3. `@semantic-release/git` commits `Cargo.toml`, `Cargo.lock`, `qlty/plugins/linters/tangle/plugin.toml`, `README.md` and `scripts/qlty-smoke.sh` as `chore(release): <version> [skip ci]`. Core tags it and pushes both.
- **`build` matrix**, gated on `needs.release.outputs.tag != ''`: checks out the tag and checks it matches the workspace version. It builds each target and packs `tangle-<target>.tar.gz`, the platform npm package and the wheel.
- **`github` job**, same gate:
  - builds the npm root package with `package.py npm-root <tag> dist/npm <release-download-url>`, so each platform `optionalDependency` is that platform package's asset URL;
  - runs `npm pack` on it;
  - runs `scripts/release-assets.sh <tag> dist`.

  It runs in a per-tag concurrency group, so a dispatch or re-run never uploads alongside another run for the same tag. There is no npm or PyPI job, no `id-token` permission and no `environment:`.
- **`scripts/release-assets.sh`** (with `GH_TOKEN` from the job):
  1. Creates the release when it is missing: `--verify-tag --generate-notes`, `--prerelease` for a `-` tag, and `--latest=false` unless the tag is the newest plain `v*` tag.
  2. Lists assets through `gh api` and deletes any whose state is not `uploaded`. Those are interrupted uploads, which were never downloadable.
  3. Downloads each `uploaded` asset over its local copy, so it is kept byte for byte. Consumer lockfiles pin it.
  4. Uploads what is missing, in this order:
     - the four `tangle-<target>.tar.gz`, the platform npm packages and the wheels;
     - the npm root package, only once every platform package is `uploaded`, because npm silently skips an optional dependency that 404s and writes a lockfile without it;
     - `SHA256SUMS` over everything.

     Uploads go through the REST endpoint with explicit content types: `.tgz` as `application/x-npm-tarball` and `.whl` as `application/x-wheel+zip`, neither of which Qlty treats as a downloadable archive. A probe on a throwaway draft release confirmed that GitHub stores these types verbatim and lists assets by name, so only the types, not the upload order, keep Qlty to the tarballs.
  5. Fails unless every asset is `uploaded` and the four tarballs are the only assets Qlty would consider.

  `--check-types <files>` runs the content-type rule offline.
- **Release tooling** (`tools/release/`):
  - a private `package.json` with exact devDependencies: semantic-release 25.0.9, @semantic-release/exec 7.1.0, @semantic-release/git 11.0.1 and conventional-changelog-conventionalcommits 10.4.1;
  - npm `overrides` that replace `@semantic-release/npm` and `@semantic-release/github` with stubs in `tools/release/stubs/`. These are only semantic-release defaults and are never loaded with our plugin list; each stub throws if loaded. Without them, `@semantic-release/npm` brings a bundled npm whose tar/glob/minimatch have advisories osv-scanner reports;
  - a committed `package-lock.json`: 244 packages, `npm audit` 0, gated by osv-scanner through `tangle check` with no exemption.

### Versions and packaging

- **`scripts/set-version.py`** (standard library only):
  - refuses non-semver input, and any version with no PEP 440 form (package.py's rule);
  - sets the version in `Cargo.toml`'s `[workspace.package]` and every workspace member's `Cargo.lock` entry;
  - sets the Qlty plugin's `latest_version` and `known_good_version`;
  - updates the README's pins: the npm URL (once, as tag and filename), the four wheel URLs (tag and PEP 440 version), `cargo install … --tag` and the Qlty snippet;
  - updates the plugin version in `scripts/qlty-smoke.sh`.

  Every pattern must match its exact expected count.
- **`scripts/package.py`:** `npm-root` takes the asset base URL. Package names stay `@onerlaw/tangle[-<os>-<cpu>]`, which are now only names in `node_modules`.
- **CI** (`ci.yml`) runs three checks:
  - a clean `npm ci --prefix tools/release` under SHA-pinned Node 24;
  - a set-version round trip: `99.0.0-rc.1`, then `cargo metadata --locked --format-version 1` (not `--offline`, which fails where wasm-only crates were never downloaded), then `git checkout -- .`;
  - `scripts/package-smoke.sh`. It serves the packages the way a GitHub release download does (a 302 to a blob served as octet-stream, with HEAD supported), installs `tangle` by URL with npm (root plus platform via the URL `optionalDependencies`, lockfile `sha512`) and with uv, and runs `release-assets.sh --check-types` on the files.
- **The cached checkov venv** links its Python outside tangle's cache, so a CI cache restore left it dangling. tangle now treats such a venv as missing and rebuilds it (`crates/tangle-external/src/catalog.rs`).

### Conventional Commits gate (`.github/workflows/commits.yml`)

- Triggers on `pull_request` with types opened, edited, synchronize and reopened, under `contents: read`.
- Checks out with `fetch-depth: 0`.
- `scripts/check-commits.sh` checks the PR title (passed through `env`) and every non-merge commit subject in `base.sha..head.sha` against `type(scope)?!?: subject`, or GitHub's `Revert "…"` subject. Types: feat, fix, perf, refactor, docs, test, build, ci, chore, revert, style.
- Both are checked because the repo allows merge, squash and rebase merges, and the squash title is `COMMIT_OR_PR_TITLE`.
- The check is advisory until made required.

### Docs

- **README Install:**
  - npm by release URL;
  - a `pyproject` dependency group of four marker-gated wheel URLs (with pip's `--group` and `#sha256=` caveat);
  - `cargo install`, and the Qlty tarballs;
  - the tested consumers (npm, pnpm, uv);
  - that the first npm install without a lockfile downloads every platform package;
  - that Dependabot does not bump URL dependencies;
  - that the snippets work once the named release is complete.
- **README Releases:**
  - commit types and their effect, including revert → patch and 0.x → 1.0.0;
  - how this repository's squash defaults decide the version;
  - the never-replace upload rules;
  - recovery: re-run failed jobs, the `tag` dispatch (for tags cut since this change), and the manual fix when the Qlty assertion fails;
  - the merge race;
  - that `main` stays unprotected.
- **Other texts updated to GitHub-only hosting:** `packaging/npm/tangle/README.md`, `package.py`'s docstring and wheel README, `tools/release/README.md`, the comments in `ci.yml`, `release.yml` and `bin/tangle.js`.

### First release

This PR is titled `ci: …`, so its squash merge releases nothing. The first run after merge proves the no-release path live. The next `feat` or `fix` merge cuts the first hosted release; it needs no registry setup. v0.1.0 predates this change and carries only the tarballs.

### Cadence

Per merge, semantic-release's native model. Merges without releasable commits release nothing, so this is no noisier than nightly. A nightly cadence would only add a `schedule:` trigger.

## Success criteria

1. **Local release run.** A scratch clone pushes to a local bare remote (`--repository-url file://<bare>`), with `GITHUB_OUTPUT` pointing at a temp file. On a `main` with a new `feat:` commit since v0.1.0, `semantic-release --no-ci`:
   - creates `chore(release): 0.2.0 [skip ci]`, changing exactly Cargo.toml, Cargo.lock, plugin.toml, README.md and qlty-smoke.sh;
   - tags it `v0.2.0` and pushes both;
   - writes `version=0.2.0` and `tag=v0.2.0`;
   - leaves `cargo metadata --locked` passing at the tag.

   With only `ci:`/`docs:` commits it creates no commit or tag and writes no version.
2. **Commit check script.** `scripts/check-commits.sh` exits 0 on conventional titles and subjects, and non-zero, naming the offender, on others. `commits.yml` runs on this PR and passes.
3. **Workflow shape.** `release.yml`:
   - triggers on push to main and on `workflow_dispatch` with a validated `tag`;
   - gates every downstream job on the release job's `tag` output and checks out that tag;
   - has no step that reads `GITHUB_REF_NAME`;
   - has no npm or PyPI job, no `id-token` and no `environment:`;
   - publishes through `scripts/release-assets.sh`;
   - keeps its file name.
4. **Self-check and tests.** `tangle check .` reports 0 findings with no new exemption or `exclude`; that covers actionlint, zizmor, shellcheck, osv-scanner (including `tools/release/package-lock.json`) and trufflehog. `cargo test --workspace` passes. CI passes too: its clean release-tooling install, the set-version/`cargo metadata --locked` round trip, and the package smoke.
5. **Docs.** The README and the other texts document everything in the Docs section above.
6. **Asset hosting.**
   - CI's package smoke installs `tangle` by URL through npm and uv from a GitHub-like server and asserts the content-type rule.
   - `release-assets.sh` was run against a fake `gh` on these cases:
     - a fresh release, which uploads in order;
     - a re-run on a complete release, which uploads nothing and keeps the published bytes;
     - a partial release (one asset `open`, one missing), which is repaired without changing an uploaded asset;
     - a failed platform upload, after which the root is not uploaded and a re-run repairs it;
     - a stray platform-named archive, which fails the final assertion.

## Open Questions

- None blocking. After merge, the first push-to-main run proves the no-release path live; the first hosted release comes with the next `feat` or `fix` merge.
