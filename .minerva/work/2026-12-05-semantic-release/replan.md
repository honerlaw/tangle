# Replans: semantic-release

## 2026-12-05 — Host every release artifact on GitHub; drop npm and PyPI publishing

### Original plan
- `release.yml` published through three channels after semantic-release tagged.
  - **GitHub release:** `tangle-<target>.tar.gz` + `SHA256SUMS`.
  - **npm:** `@onerlaw/tangle` plus four `@onerlaw/tangle-<os>-<cpu>` packages, published with OIDC trusted publishing.
  - **PyPI:** four `onerlaw-tangle` wheels, also trusted publishing.
- npm and PyPI ran in jobs under environment `release`.
- The README told the user to register trusted publishers and land a release within npm's two-day window.
- **Recovery:** npm skipped versions already published, PyPI used `skip-existing`, and the GitHub job re-uploaded with `--clobber`.
- **Dist-tags:** `next` for pre-releases, `previous` for an older dispatched tag.

### What changed
While PR #10 was in CI, the user asked to host releases on GitHub instead of publishing to npm and PyPI, "so I can keep everything rather contained to the repo". They chose to fold this into PR #10. Checked before drafting:
- **npm.** A root package whose `optionalDependencies` point at release-asset URLs installs from its own URL. npm fetches each platform tarball once to read its manifest, installs only the matching one, and `package-lock.json` records every URL with its `sha512` plus `os`/`cpu`. `npm ci` reinstalls from the lockfile. GitHub Packages' npm registry was rejected because it needs a token even for public packages.
- **PyPI.** GitHub Packages has no Python registry. A `pyproject` dependency group with four direct wheel URLs, each with a `sys_platform`/`platform_machine` marker, `uv lock`s all four sha256 and installs the matching wheel.
- **Qlty conflict.** Qlty (`qlty-check/src/tool/github.rs`) has no asset-name filter. It takes the first release asset whose content type is an archive type (octet-stream, gzip, x-gtar, x-xz, zip) and whose name contains the OS and CPU (`x64` counts). Wheel filenames must carry their platform tags, so platform-named npm or wheel assets would compete with `tangle-<target>.tar.gz`.
- **Content-type workaround.** npm and uv installed unchanged from a server that labels `.tgz` as `application/x-npm-tarball` and `.whl` as `application/x-wheel+zip`, neither of which Qlty accepts. Those were fresh caches over HTTP; the reproduction is under `/private/tmp/claude-501/-Users-derekhonerlaw-Development-analyzer/a508056c-9ccc-4f3b-849d-10ed07a7e0b7/scratchpad/sr/urlexp`.
- The repository is public, so release downloads need no authentication.

### New plan
- **`release.yml`.**
  - The `npm` and `pypi` jobs, their `id-token: write`, and the `release` environment are removed.
  - `release`, the `build` matrix (it still makes the tarball, the platform npm package and the wheel per target) and the `workflow_dispatch` tag input are unchanged.
  - The `github` job downloads the artifacts. It builds the root npm package with `package.py npm-root <tag> dist/npm <base-url>`, where `<base-url>` is `https://github.com/honerlaw/tangle/releases/download/<tag>`, then runs `npm pack` on it and runs `scripts/release-assets.sh <tag> dist`.
- **`scripts/release-assets.sh`** (new, `GH_TOKEN` from the job). It reads the release's assets through `gh api …/releases/<id>/assets`, and only an asset in state `uploaded` counts as existing. Steps:
  1. **Create the release when it is missing:** `--verify-tag --generate-notes`, plus `--prerelease` for a tag containing `-`.
  2. **Delete broken uploads:** any asset in a state other than `uploaded` is deleted; nobody can have locked one that was never downloadable.
  3. **Download existing assets:** the `uploaded` ones replace the local copies. Existing `uploaded` assets are never replaced, because consumer lockfiles pin their hashes and a rebuild need not be byte-identical.
  4. **Upload missing assets in a fixed order:** every `tangle-<target>.tar.gz` first (should GitHub ever relabel a content type, Qlty's first match is still a tarball), then every platform npm `.tgz` and every `.whl`. Then the root npm `.tgz`, but only once every platform `.tgz` is `uploaded`, because npm silently drops an optional URL dependency that 404s and would write a broken lockfile. `SHA256SUMS` comes last.
  5. **Uploads go through `gh api`,** with an explicit `Content-Type` from one mapping function (`asset_type`): `.tar.gz` gets `application/x-gtar` (as today), `.tgz` gets `application/x-npm-tarball`, `.whl` gets `application/x-wheel+zip`, and `SHA256SUMS` gets `text/plain`. `gh release upload` cannot set a type: it would label `.tgz` x-gtar and `.whl` octet-stream, both of which Qlty accepts.
  6. **`SHA256SUMS`** is written over every asset once every expected asset is `uploaded`. Uploaded assets are kept byte for byte, so a published `SHA256SUMS` never changes.
  7. **Final assertion:** it reads the release back and fails unless every expected asset is `uploaded`, and the archive-typed assets whose names carry OS and CPU tokens are exactly the four `tangle-<target>.tar.gz`. The Qlty guarantee becomes a release-time check.

  A re-run or a tag dispatch therefore only fills gaps and repairs broken uploads.
  - `asset_type` and the Qlty token check can be called on their own (`release-assets.sh --type <file>`). CI runs them over the real artifact names from the package smoke, expecting `.tar.gz` to get an archive type and `.tgz`, `.whl` and `SHA256SUMS` to get none of Qlty's accepted types.
- **`scripts/package.py`.** `npm-root` takes the base URL and sets each platform `optionalDependency` to `<base>/onerlaw-tangle-<os>-<cpu>-<version>.tgz`, the name `npm pack` gives it. Package names stay `@onerlaw/tangle[-<os>-<cpu>]`; they are now only names in `node_modules`, and `bin/tangle.js` is unchanged.
- **`scripts/package-smoke.sh`** (run in CI) serves the packaged npm tarballs and wheel from a local server that behaves like GitHub's download path. `/releases/download/<tag>/<file>` returns a 302 to a signed `/blob/…` path, which is served as `application/octet-stream`, and HEAD is supported. The smoke then:
  - installs the root npm package by URL, with the platform package coming through the root's URL `optionalDependencies`, and checks the lockfile has `sha512`;
  - installs the wheel by URL with `uv pip install` into a fresh venv;
  - checks both `tangle --version`, as now;
  - runs `release-assets.sh --type` over the artifact names it built.
- **`scripts/set-version.py`.**
  - It rejects any version without a PEP 440 form, using package.py's conversion rule. semantic-release on main only produces plain versions.
  - It rewrites the README's version-bearing install snippets, each pattern with an exact count:
    - one npm URL, carrying the version as the tag (`v0.2.0`) and in the filename (`onerlaw-tangle-0.2.0.tgz`);
    - four wheel URLs, each carrying the tag and the PEP 440 version.
- **README.**
  - **Install:**
    - npm by release URL (the lockfile pins `sha512`);
    - a `pyproject` dependency group with the four marker-gated wheel URLs. `uv.lock` pins `sha256`, and pip 25.1+ can use `--group`, but it has no lockfile unless the URLs carry `#sha256=` fragments;
    - `cargo install --git --tag`;
    - Qlty.
  - **Install also notes:**
    - npm, pnpm and uv are the tested consumers;
    - the first npm install without a lockfile downloads all four platform tarballs to read their manifests;
    - Dependabot does not bump URL dependencies, so upgrading means changing the version in the URLs;
    - the snippets point at the latest tagged release and work once its GitHub release is complete.
  - **Releases** drops the trusted publishers, the two-day window, npm dist-tags and provenance. Recovery: re-run the failed jobs, or dispatch with a `tag:`. Either repairs broken uploads, uploads only missing assets, and never replaces an `uploaded` one. This applies to tags cut after this change, since a dispatch checks out the tag's own scripts. If the final assertion fails, delete the extra or mislabelled assets by hand and re-run.
- **Other stale npm/PyPI publishing text, all updated:**
  - `packaging/npm/tangle/README.md`, which shows a registry install;
  - `scripts/package.py`: its docstring, and the README it embeds in every wheel's METADATA (`uv add --dev onerlaw-tangle`);
  - `tools/release/README.md`, line 16;
  - the `ci.yml` comment on the Packaging smoke step;
  - `release.yml`'s header (its npm, PyPI, OIDC and provenance paragraphs);
  - `bin/tangle.js`: its comment "pinned to this exact version";
  - the proposal, every section, through promote's rewrite: the file name stays because the README, `tools/release/` and the bump commit's history name it; the environment is gone;
  - `scripts/package-smoke.sh`: its header and closing message;
  - this unit's two knowledge entries, line by line.
- **Kept from the reviewed plan:** semantic-release on push to main, `.releaserc.json`, `tools/release/` with the stubs, `commits.yml`, the checkov-venv fix, and the concurrency groups.
- **Removed because their reason is gone:** the npm-`previous` dist-tag logic and PyPI `skip-existing`.
- **This unit's two new knowledge entries** (unmerged, so editable) are revised to match. One records the GitHub-only hosting decision and the Qlty content-type constraint.

### Success criteria changes
- **3. Workflow shape:** no `npm` or `pypi` job, no `id-token` permission and no `environment:`. The `github` job publishes through `scripts/release-assets.sh`, and the file name is kept. Triggers, the dispatch tag, gating and the absence of `GITHUB_REF_NAME` stand.
- **6 (new). Asset hosting.**
  - CI's `package-smoke.sh` installs `tangle` by URL through npm (root plus platform via URL `optionalDependencies`, lockfile `sha512`) and through uv. It runs against a local server that behaves like GitHub: a 302 to an octet-stream blob, with HEAD supported.
  - It also asserts that `release-assets.sh --type` gives `.tar.gz` an archive type, and gives `.tgz`, `.whl` and `SHA256SUMS` none of Qlty's accepted types.
  - `release-assets.sh`'s upload order, its skipping and deleting by state, and its final read-back assertion are present in the script and run locally against a fake `gh`. Shown: a partial earlier upload (one asset in state `open`, one missing) is repaired without replacing an `uploaded` asset, and the root `.tgz` is not uploaded while a platform `.tgz` is missing.
- **5. Docs:** the new Install and Releases text, plus every file in the "other stale text" list.
