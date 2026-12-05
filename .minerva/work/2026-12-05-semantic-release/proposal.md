# Proposal: semantic-release

**Date**: 2026-12-05
**Status**: Shipped (2026-12-05)

## Goal

Every merge to `main` that carries a releasable conventional commit (`feat`, `fix`, `perf`, `revert`, or a breaking change) cuts a tangle release automatically:
- semantic-release (https://semantic-release.org/) picks the version, commits the version bump and pushes the `v*` tag;
- the existing build and publish jobs then ship that tag to GitHub releases, npm and PyPI in the same workflow run.

A merge with no releasable commit (`ci`, `docs`, `chore`, …) releases nothing. A pull-request check holds titles and commit subjects to Conventional Commits, so the version is derivable from every commit that passes it. The check is advisory until made a required check, and a commit that skips it releases nothing rather than the wrong version.

## Why

- Today a release is a hand-made tag that must match a hand-bumped `Cargo.toml` version. The only release, v0.1.0, predates all four conventions-engine phases, and nobody has cut one since.
- Repositories pin tangle by version and checksum, so new work only reaches them through a release.
- The user asked for semantic-release by name, cutting versions "on merge to main or nightly or something".

## Approach

### Release workflow (`.github/workflows/release.yml`)

The file name and the `release` environment stay the same, because the npm and PyPI trusted publishers are registered against them.

- **Triggers.**
  - `push` to `main`.
  - `workflow_dispatch` with an optional `tag` input. With a tag, the release job skips semantic-release. It checks that the tag exists and matches `v<semver>`, then hands it downstream; this re-publishes a half-finished release. Without a tag, the job runs semantic-release as a push would.
  - The `v*` tag trigger goes away, because tags pushed with `GITHUB_TOKEN` start no workflow. The downstream jobs therefore run in the same workflow.
  - Concurrency: never cancelled; pushes to main share one group (GitHub keeps one pending run, so a third push replaces the second's pending run, harmlessly), and each tag dispatch gets its own group so a merge cannot cancel it.
- **`release` job** (`contents: write`):
  - a `given` step that, on a tag dispatch, validates and outputs the tag; the remaining steps run only when it is skipped;
  - checkout with `fetch-depth: 0` and `persist-credentials: false` (semantic-release pushes with `GITHUB_TOKEN` itself);
  - SHA-pinned `actions/setup-node` with Node 24 and `package-manager-cache: false`;
  - `npm ci --ignore-scripts --prefix tools/release`;
  - `tools/release/node_modules/.bin/semantic-release` run from the repo root.

  The job's output `tag` (from the dispatch or from semantic-release's `$GITHUB_OUTPUT`) is empty when nothing was released. semantic-release 25.0.9 rather than 26, which needs Node ≥ 26.13.
- **`.releaserc.json`** (repo root): `branches: ["main"]` and `tagFormat: "v${version}"`. Plugins, in order:
  1. `@semantic-release/commit-analyzer`, conventionalcommits preset:
     - feat → minor;
     - fix and perf → patch; revert → patch through an explicit `releaseRules` entry, because the default revert rule fires only on a body carrying `This reverts commit <sha>.`;
     - `!` or `BREAKING CHANGE` → major. On 0.x that means 1.0.0, semantic-release's default, which is accepted and documented.
  2. `@semantic-release/exec`:
     - `prepareCmd` runs `python3 scripts/set-version.py ${nextRelease.version}`;
     - `publishCmd` writes `version` and `tag` to `$GITHUB_OUTPUT`;
     - only the computed version is ever templated into a command.
  3. `@semantic-release/git`: commits `Cargo.toml`, `Cargo.lock`, `qlty/plugins/linters/tangle/plugin.toml`, `README.md` and `scripts/qlty-smoke.sh` as `chore(release): <version> [skip ci]`. semantic-release tags that commit and pushes both.
- **Downstream jobs** (`build` matrix → `github`, `npm`, `pypi`):
  - each `needs: release`, runs only `if: needs.release.outputs.tag != ''` and checks out the release tag;
  - every former `GITHUB_REF_NAME` use reads `RELEASE_TAG` from `env:`: the tag-match check, both `package.py` calls, `gh release create` with its title and prerelease case, the npm-root call and the npm dist-tag case;
  - the tag-match check now guards the bump commit;
  - every publish step is idempotent: the npm loop skips a package whose version is already published, PyPI uses `skip-existing: true`, and the GitHub job uploads with `--clobber` when the release exists;
  - npm publishes `next` for a pre-release, `latest` otherwise, and `previous` for a dispatched tag older than npm's current `latest`.
  - If npm or PyPI fails, for example before the trusted publishers are registered, "Re-run failed jobs" retries from the uploaded artifacts. Once that window has passed, the `tag` dispatch does it.
- **Release tooling** (`tools/release/`):
  - a `package.json` (`"private": true`) with exact devDependencies: semantic-release 25.0.9, @semantic-release/exec 7.1.0, @semantic-release/git 11.0.1 and conventional-changelog-conventionalcommits 10.4.1;
  - npm `overrides` that replace `@semantic-release/npm` and `@semantic-release/github` with local stubs in `tools/release/stubs/`. Each stub throws when loaded, so enabling either plugin, or losing `.releaserc.json` and falling back to the defaults, fails the run instead of silently skipping steps;
  - a committed `package-lock.json`.

  The two plugins are only named among semantic-release's defaults and never loaded with our plugin list. Without the stubs, `@semantic-release/npm` installs `npm` and its bundled tar/glob/minimatch, which have about 24 advisories. With them, the lockfile holds 244 packages and `npm audit` reports 0. osv-scanner keeps gating this lockfile through `tangle check`, with no exemption and no `exclude`. `node_modules/` is git-ignored.

### `scripts/set-version.py` (standard library only)

- Refuses a string that is not semver.
- Sets the version in each of these places:
  - `Cargo.toml`: `[workspace.package] version`;
  - `Cargo.lock`: every workspace member's entry (the entries with no `source`);
  - the Qlty plugin's `latest_version` and `known_good_version`;
  - `README.md`: the `cargo install … --tag v<version>` line and the Qlty snippet's `tag` and `version`;
  - `scripts/qlty-smoke.sh`: the plugin version it enables.
- Each pattern must match its expected count or the script exits, so a drifted file fails the release instead of being skipped.
- CI proves the lockfile stays consistent: bump to a throwaway version (`99.0.0-ci.1`), run `cargo metadata --locked --format-version 1` (not `--offline`, which fails where wasm-only crates were never downloaded), restore with `git checkout -- .`.
- CI also runs a clean `npm ci --ignore-scripts --prefix tools/release` under the release job's own SHA-pinned setup-node (Node 24). The lockfile records npm's quirky paths for `file:` overrides, so a runner npm that reads them differently fails on a PR, not at release time.

### Conventional Commits gate (`.github/workflows/commits.yml`)

- Triggers on `pull_request` with types opened, edited, synchronize and reopened, under `contents: read`.
- Checks out with `fetch-depth: 0`.
- `scripts/check-commits.sh` checks the PR title (passed through `env`) and every non-merge commit subject in `base.sha..head.sha` against `type(scope)?!?: subject`, or GitHub's `Revert "…"` subject. Types: feat, fix, perf, refactor, docs, test, build, ci, chore, revert, style.
- Both are checked because the repo allows merge, squash and rebase merges, and the squash title is `COMMIT_OR_PR_TITLE`.
- The check is advisory until made required.

### Docs

The README's Install, Qlty and Development sections are updated. A new release section covers:
- release on merge;
- the commit types and their version effect, including revert → patch and 0.x → 1.0.0 on a breaking change;
- how this repository's squash default (`COMMIT_OR_PR_TITLE`, body `COMMIT_MESSAGES`) decides the version: a single-commit PR lands its commit's subject, any commit's `BREAKING CHANGE:` footer counts, and the "Pull request title" default would make the title alone decide;
- the trusted-publisher prerequisite. A new npm trusted publisher must publish within two days, so the first releasable merge has to land soon after registering;
- recovery: re-run failed jobs, the `tag` dispatch (idempotent publishing, `previous` for an older tag), and a run that loses a concurrency race releasing on the next run;
- that pre-releases are not cut automatically (a dispatched pre-release tag still publishes under npm `next`);
- the lock-in: main stays unprotected, or the release job gets a bypass;
- that npm provenance and PyPI attestations name the merge commit one before the bump.

### First release

This PR is titled `ci: …`, so merging it releases nothing. The first run after merge proves the no-release path live. v0.2.0 comes with the next `feat` merge, after the user registers the trusted publishers. No commit since v0.1.0 parses as releasable.

### Cadence

Per merge, semantic-release's native model. Merges without releasable commits release nothing, so this is no noisier than nightly. A nightly cadence would only add a `schedule:` trigger.

## Success criteria

1. **Local release run.** Set up a scratch clone that pushes to a local bare remote (`--repository-url file://<bare>`), with `GITHUB_OUTPUT` pointing at a temp file. On a `main` that holds a new `feat:` commit since v0.1.0, `semantic-release --no-ci` with this config and tooling:
   - creates `chore(release): 0.2.0 [skip ci]`, changing exactly Cargo.toml, Cargo.lock, plugin.toml, README.md and qlty-smoke.sh;
   - tags it `v0.2.0` and pushes both to the bare remote;
   - writes `version=0.2.0` and `tag=v0.2.0`;
   - leaves `cargo metadata --locked` passing at the tag (verified both with and without `--offline`).

   With only `ci:`/`docs:` commits since the last tag, it creates no commit or tag and writes no version.
2. **Commit check script.** `scripts/check-commits.sh` exits 0 on conventional titles and subjects. It exits non-zero, naming the offender, on a non-conventional one (for example "tangle phase 4: …"). `commits.yml` runs on this PR and passes.
3. **Workflow shape.** `release.yml`:
   - triggers on push to main and on `workflow_dispatch` with a `tag` input. Given a tag, the release job checks that it exists and matches `v<semver>`, skips semantic-release and outputs it;
   - gates every downstream job on the release job's `tag` output and checks out that tag;
   - has no step that reads `GITHUB_REF_NAME`;
   - keeps the file name and the `release` environment.
4. **Self-check and tests.** `tangle check .` reports 0 findings with no new exemption or `exclude`: actionlint, zizmor, shellcheck, osv-scanner (including `tools/release/package-lock.json`) and trufflehog. `cargo test --workspace` passes. CI's clean `npm ci --prefix tools/release` and its set-version/`cargo metadata --locked` round trip pass.
5. **Docs.** The README documents everything in the Docs section above.

## Open Questions

- None blocking. After merge, the first push-to-main run proves the no-release path live. The first real release needs the user to register the trusted publishers.
