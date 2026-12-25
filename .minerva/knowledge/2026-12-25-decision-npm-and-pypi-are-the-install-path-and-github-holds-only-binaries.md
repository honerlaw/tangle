# npm and PyPI are the install path; a GitHub release holds only the binaries

**Date**: 2026-12-25
**Type**: decision
**Theme**: releases
**Summary**: Each release publishes to npm and PyPI by tokenless OIDC; GitHub releases carry four binaries and SHA256SUMS
**Context**: .minerva/work/2026-12-23-publish-to-npm-and-pypi (see git history if the worktree has been cleaned up)

## Context
From 2026-12-05 tangle was hosted only on GitHub releases, installed by long asset URLs with no
Dependabot or Renovate bumps. That was a choice about readiness. On 2026-12-23 the user confirmed
tangle was ready to be public at its per-merge cadence and wanted it easy to install, for their own
repositories and for others. This entry restates the parts of the 2026-12-05 decision that still hold.

## Finding
**Hosting (changed).**
- npm carries `@onerlaw/tangle` and four `@onerlaw/tangle-<os>-<cpu>` packages, which the root pins
  by exact version as optional dependencies. PyPI carries four `onerlaw-tangle` wheels. The name is
  under `onerlaw`, the repository under `honerlaw`.
- Both registries trust `release.yml` in the GitHub environment `release` (deployments from `main`
  only, no reviewers), through OIDC. No registry token exists. Publishing needs no approval.
- A GitHub release carries the four `tangle-<target>.tar.gz` the Qlty plugin downloads and
  `SHA256SUMS`. Releases up to v3.1.1 keep their npm packages and wheels, because lockfiles pin
  those URLs.
- crates.io (ten crates would become public API) and Homebrew (one version per machine, where each
  repository should pin its own) were left for later.

**Release flow (unchanged).**
- Every push to `main` runs semantic-release (`tools/release/`, `.releaserc.json`). A `feat`, `fix`,
  `perf`, `revert` or breaking commit makes a release; anything else makes none, so per-merge is no
  noisier than nightly. `scripts/set-version.py` bumps the version, and the run commits
  `chore(release): <version> [skip ci]` and tags it.
- The build and the three publish jobs (`npm`, `pypi`, `github`) run in the same workflow run,
  because a tag pushed with `GITHUB_TOKEN` starts no workflow. They are independent, so one can fail
  and be re-run without the others.
- `workflow_dispatch` with `tag: v<semver>` publishes an existing tag. It runs the tag's own scripts,
  so tags whose `release.yml` has no `id-token: write` (up to v3.1.1) are refused.

## Implications
- `main` must stay unprotected, or a ruleset must let GitHub Actions bypass it: the release job
  pushes its bump commit.
- With the squash default, a single-commit pull request lands its commit's subject, not the PR title.
- Every place a version is written needs a pattern in `scripts/set-version.py`, which fails unless
  each matches its expected count, and an asset entry in `.releaserc.json`.
- Provenance names the merge commit, one before the version bump.
- npm, pnpm and uv keep an existing URL dependency when asked to add the package by name, and
  report success. Moving a repository off a release URL needs `@latest` (npm, pnpm) or deleting the
  URL lines first (uv).
- The npm root at the bootstrap version and the one on that version's GitHub release share a name
  and version but not bytes.

## Related
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — supersedes: hosting moved to the registries; the release flow is restated here
- [[2026-12-25-constraint-published-artifacts-are-permanent-and-trusted-publishers-are-fragile]] — the rules the publish jobs follow
- [[2026-12-05-constraint-semantic-release-default-plugins-drag-in-a-vulnerable-npm]] — why the workflow publishes with the npm CLI rather than semantic-release's plugin
- [[2026-11-29-reference-qlty-plugin-mechanics]] — why the binaries stay on GitHub releases
