# Proposal: publish-to-npm-and-pypi

**Date**: 2026-12-23
**Status**: Shipped (2026-12-25)

## Goal

Every release publishes `@onerlaw/tangle` and its four platform packages to npm, and the four `onerlaw-tangle` wheels to PyPI, with tokenless (OIDC) trusted publishing. The registries become the one documented install path. A new GitHub release carries only the four `tangle-<target>.tar.gz` binaries and `SHA256SUMS`; releases already cut keep every asset they have.

This supersedes the hosting half of `2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main` ("hosting is GitHub releases only"). Release-on-merge, semantic-release and the version bump are unchanged.

## Why

- Installing by release URL is awkward: long URLs, four marker-gated wheel lines in `pyproject.toml`, and no Dependabot or Renovate bumps. `tryanllm`, the one repository that has adopted tangle, pins `https://github.com/honerlaw/tangle/releases/download/v3.0.0/onerlaw-tangle-3.0.0.tgz` in `package.json`.
- The user wants tangle installable by people outside their own repositories, who look on npm and PyPI.
- The GitHub-only choice of 2026-12-05 ("so I can keep everything rather contained to the repo") was about readiness. The user has confirmed tangle is ready to be public at its per-merge release cadence.
- npm and PyPI fit how tangle is consumed: a gate each repository pins as a dev dependency in its own package manager, so the lockfile keeps local and CI versions identical. crates.io (ten crates become public API) and Homebrew (one machine-wide version) are left for a later unit.

## Approach

One work unit, one pull request, titled `feat: …`. Merging it cuts the next minor release, the first one published by the workflow. It is not a breaking release: the CLI is unchanged and every existing URL pin keeps installing.

### Facts this design rests on

Checked on 2026-12-23 against the npm and PyPI documentation and this repository:

- **npm needs the package to exist first.** `npm trust` documents "The package you're configuring must already exist on the npm registry." So each of the five npm packages needs one publish by a logged-in person before a trusted publisher can be registered for it.
- **A new npm trusted publisher expires after 2 days unused**: "A newly created trusted publisher configuration must complete its first successful publish within 2 days." An expired one is deleted and recreated.
- **A new npm trusted publisher allows only staged publishing** unless direct `npm publish` is also allowed. Staged publishing needs a 2FA approval per package per release.
- **npm's documentation gives both one and ten** as the limit of trusted publishers per package.
- **npm does not verify a trusted publisher when it is saved**, so a wrong one shows only when the publish job runs.
- **npm trusted publishing needs npm 11.5.1 and Node 22.14.0** on a GitHub-hosted runner, with `id-token: write`. Node 24 currently ships npm 11.21.3. `npm trust` needs npm 11.15.0 and account-level 2FA.
- **npm generates provenance by itself** under trusted publishing from a public repository; `--provenance` is not needed.
- **PyPI has pending publishers**: one can be registered for a project that does not exist, and the first upload creates the project. It does not reserve the name until then.
- **The released wheels pass `twine check`** (two v3.1.0 wheels, run locally). PyPI's server-side validation is stricter.
- **The earlier publish jobs exist in git history** at commit `ce1189e` (`release.yml`, `scripts/package.py`, `scripts/package-smoke.sh`), from before the GitHub-only replan.
- **Merging is manual**: the repository has auto-merge off, no environments, no rulesets and no secrets.

### 1. Packages (`scripts/package.py`)

- `npm-root <version> <out-dir>`: the root package's `optionalDependencies` pin each `@onerlaw/tangle-<os>-<cpu>` by exact version. The release-URL argument goes.
- The text inside each package is its registry project page. The npm root README (`packaging/npm/tangle/README.md`) and the wheel's long description become a short description: what tangle is, the registry install command, a link to the documentation. Neither mentions release URLs.
- `LICENSE` changes its holder line to `Copyright (c) 2026 Onerlaw` (the user's decision on 2026-12-23). PR #17 already ships the file in every npm package, wheel and tarball, so later releases carry the new line. v3.1.1 and earlier keep the old one.

### 2. Release workflow (`.github/workflows/release.yml`)

- **`npm` job** (`needs: [release, build]`, gated on the tag like the others):
  - checks out the tag, sets up Node 24 with the npm registry URL, and fails with a clear message if `npm --version` is below 11.5.1;
  - builds the root package and publishes the four platform packages first and the root last, so the root never names a platform package that is missing;
  - skips any `name@version` the registry already has (`npm view`), so a re-run or a tag dispatch publishes only what is missing;
  - publishes a pre-release version under the `next` dist-tag, and a version older than the current `latest` under `previous`, so `latest` never moves back;
  - does the publishing in `scripts/publish-npm.sh`, which the bootstrap and the CI smoke also run.
- **`pypi` job** (`needs: [release, build]`): uploads `dist/pypi` with `pypa/gh-action-pypi-publish`, pinned by commit, with `skip-existing: true`. The action is PyPI's documented route and generates attestations by default under trusted publishing, so it is preferred over `uv publish`. Its README advises against `skip-existing` on PyPI in general; it is used here because it matches the never-replace rule: when a tag is rebuilt with different bytes, the first published wheel stays.
- Both jobs run under the GitHub environment `release`, with `permissions: id-token: write`, no secret. `pypi` has a per-tag concurrency group; `npm` has one group for every tag, because it reads `latest` before it publishes.
- **`github` job**: no longer builds the URL-style npm root. It uploads the four tarballs and `SHA256SUMS`.
- The three publish jobs are independent. One can fail and be re-run without the others.
- **Tag dispatch**: a dispatch runs this workflow with the tag's own scripts, and tags up to v3.1.1 carry the URL-style scripts. The dispatch step refuses a tag whose own `release.yml` has no `id-token: write`, with a message that releases cut before registry publishing are complete.
- The header comment is rewritten for the new flow.

### 3. Upload script (`scripts/release-assets.sh`)

Shrinks to the four tarballs and `SHA256SUMS`. It keeps the never-replace rule (an `uploaded` asset is downloaded over the local copy, an unfinished one is deleted and re-uploaded), the final assertion that the tarballs are the only assets Qlty would consider, and `--check-types`. The npm-ordering logic and the `.tgz` and `.whl` content types go.

### 4. Registry setup, once

- **GitHub environment `release`**: created with deployments limited to the `main` branch and no required reviewers. Publishing stays fully automatic (the user's decision).
- **npm bootstrap script**, kept in this unit's record directory (`.minerva/work/2026-12-23-publish-to-npm-and-pypi/`) and run once by the user from the branch. For the latest release at the time it runs (v3.1.1 today) it:
  - checks `npm whoami`, npm 11.15.0 or later, and that nothing it is about to publish exists already (an existing `name@version` is skipped);
  - downloads the four platform packages from that GitHub release and verifies them against its `SHA256SUMS`;
  - builds a registry-style root for that version with this branch's `package.py`, carrying the tag's own `LICENSE` so all five packages agree;
  - publishes the four platform packages, then the root, with `--access public` under the user's login;
  - skips a package `npm trust list` already ties to `release.yml`, and registers a trusted publisher on each other one with `npm trust github <package> --repo honerlaw/tangle --file release.yml --env release --allow-publish --yes`, continuing past a failure (and registering nothing where the listing itself fails), then prints `npm trust list` for each and exits 1 if any failed.
- **PyPI**: the user registers one pending publisher for project `onerlaw-tangle` under their own PyPI account (owner `honerlaw`, repository `tangle`, workflow `release.yml`, environment `release`). The `onerlaw` PyPI organization is awaiting approval; the project moves into it later.
- No older version is back-published. npm starts at the bootstrap version and PyPI at the first workflow release.
- Known overlap: the bootstrap root on npm and the URL-style root on that version's GitHub release share a name and version and differ in bytes. This holds for the bootstrap version only. A lockfile that pinned the GitHub file records its URL and hash, so it is unaffected.

### 5. CI smoke (`scripts/package-smoke.sh`)

The fake GitHub-release server is replaced by a fake npm registry (packuments and tarballs) and a fake Python simple index, both standard library. The smoke installs by name (`npm install --save-dev --registry … @onerlaw/tangle@<version>`, `uv pip install --index-url … onerlaw-tangle==<version>`), then asserts:

- the npm lockfile records an integrity hash, and only the matching platform package is installed;
- the installed `tangle --version` matches the build, and its exit code passes through;
- `twine check` passes on the wheel;
- a re-run publishes nothing, a lagging registry counts as published, a failing one stops the run, and the `latest`, `previous` and `next` dist-tags are right;
- the existing `LICENSE` assertions and `release-assets.sh --check-types` still pass.

### 6. Versioning (`scripts/set-version.py`, `.releaserc.json`)

The README install snippets carry no version, so the npm URL pattern (1 match) and the wheel URL pattern (4 matches) are removed. The `cargo install --tag` and Qlty patterns stay, as does the PEP 440 refusal.

### 7. Docs

- README **Install**: `npm install --save-dev @onerlaw/tangle` (pnpm the same), `uv add --dev onerlaw-tangle`, the one-off `uvx --from onerlaw-tangle tangle check`, `cargo install --git`, and the prebuilt binaries.
- README **Releases**: the three publish jobs, the one-time setup above as a record, recovery (re-run failed jobs; dispatch a tag; recreate an expired trusted publisher), and the constraints (provenance names the merge commit, one commit before the version bump).
- `packaging/npm/tangle/bin/tangle.js` comment and `tools/release/README.md`: registry wording. The two stubbed semantic-release plugins stay stubbed, because the workflow publishes with the npm CLI itself.
- The documentation site (`2026-12-23-docs-site`, merged as #18 while this unit was in progress): `docs/src/install.md` and `docs/src/upgrading.md` describe the registry installs and the commands that replace a release URL, which npm, pnpm and uv otherwise keep. The `docs-sync` skill's map names `scripts/publish-npm.sh`.

### 8. Rollout order

1. Implement and review; CI is green on the pull request.
2. Create the `release` environment.
3. The user runs the bootstrap script and registers the PyPI pending publisher.
4. The user merges within 2 days of step 3.
5. Run the live checks in Success criteria against the release the merge cuts.

Nothing reaches a registry before step 3.

## Success criteria

- After the bootstrap, `npm view <package>@<bootstrap version> version` answers for all five packages, and `npm trust list <package>` shows each tied to `honerlaw/tangle`, `release.yml` and environment `release`, with direct publish allowed.
- After the merge, the release run's `npm`, `pypi` and `github` jobs pass, and `gh secret list` shows no registry token.
- In an empty project, `npm install --save-dev @onerlaw/tangle` installs exactly one `@onerlaw/tangle-<os>-<cpu>` package, the one matching the machine, and `npx tangle --version` prints the new version.
- `uvx --from onerlaw-tangle tangle --version` prints the new version.
- npm shows a provenance statement for the new version of `@onerlaw/tangle`, and PyPI lists the release as published by the trusted publisher.
- The new GitHub release holds exactly five assets: four `tangle-<target>.tar.gz` and `SHA256SUMS`. `qlty check` with the published plugin at the new version downloads its binary and runs (`scripts/qlty-smoke.sh` tests only a local build).
- Re-running every job of the release run publishes nothing twice and exits 0. A `tag` dispatch of the new tag does the same. A `tag` dispatch of `v3.1.1` is refused with the stated message.
- The asset list and `SHA256SUMS` of the v3.1.1 GitHub release are unchanged from before the merge.
- On the branch, `tangle check .` reports nothing, and `scripts/package-smoke.sh` and the version bump round trip pass in CI.
- The README has no `releases/download` install snippet for npm or Python, and `LICENSE` reads `Copyright (c) 2026 Onerlaw`.

## Open Questions

- The criteria that need a real release (all but the last two) are observed after the merge.
- PyPI's server-side validation is stricter than `twine check`, so the first wheel upload is the real test. A failure there is fixed and the `pypi` job re-run, without affecting npm or the GitHub release.
- Moving `tryanllm` to the registry install, and transferring the PyPI project into the `onerlaw` organization once it is approved, are follow-ups outside this change.
