# Releases are cut by semantic-release on merge to main, built and published in the same run

**Date**: 2026-12-05
**Type**: decision
**Theme**: releases
**Summary**: Each push to main asks semantic-release for a version; the same release.yml run bumps, tags, builds and publishes
**Context**: .minerva/work/2026-12-05-semantic-release (see git history if the worktree has been cleaned up)

## Context
Before this, a release was a hand-made `v*` tag that had to match a hand-bumped `Cargo.toml`;
only v0.1.0 was ever cut, so none of the four conventions-engine phases reached the
repositories that pin tangle by version and checksum. The user asked for semantic-release,
"on merge to main or nightly or something".

## Finding
- `.github/workflows/release.yml` runs on every push to `main`. Its `release` job runs
  semantic-release 25.0.9 (`tools/release/`, config `.releaserc.json`): commit-analyzer with
  the conventionalcommits preset plus `releaseRules` making `revert` a patch,
  `@semantic-release/exec` (prepare: `scripts/set-version.py`; publish: `version`/`tag` to
  `$GITHUB_OUTPUT`) and `@semantic-release/git` (commits the bump as
  `chore(release): <version> [skip ci]`; core tags and pushes).
- The build matrix and the GitHub, npm and PyPI jobs run in the **same workflow run**, gated
  on `needs.release.outputs.tag != ''` and checking out that tag. A tag pushed with
  `GITHUB_TOKEN` starts no workflow, so a separate tag-triggered publish workflow would
  never fire without a PAT or app token.
- Per-merge, not nightly: a merge with no `feat`/`fix`/`perf`/`revert`/breaking commit releases
  nothing, so per-merge is no noisier. Nightly would only add a `schedule:` trigger.
- `workflow_dispatch` with `tag: v<semver>` skips semantic-release and rebuilds/publishes an
  existing tag. Every publish step is idempotent (npm skips versions already published, PyPI
  `skip-existing`, an existing GitHub release gets `--clobber` uploads), and an older tag than
  npm's `latest` publishes under `previous`. Tag dispatches have their own concurrency group.
- `commits.yml` checks PR titles and non-merge commit subjects against Conventional Commits
  (plus GitHub's `Revert "…"`); advisory until made a required check.

## Implications
- `main` must stay unprotected, or a ruleset must give GitHub Actions a bypass: the release job
  pushes its bump commit with `GITHUB_TOKEN`.
- The workflow file name `release.yml` and environment `release` are what the npm and PyPI
  trusted publishers are registered against; renaming either breaks publishing. A newly
  registered npm trusted publisher must publish within two days.
- With the repo's squash default (`COMMIT_OR_PR_TITLE`, body `COMMIT_MESSAGES`), a
  single-commit PR lands its commit's subject, not the PR title, and any commit body's
  `BREAKING CHANGE:` footer counts. Setting the squash default to the PR title makes the title
  alone decide.
- On 0.x a breaking change releases 1.0.0 (semantic-release's default, accepted).
- Every place a version is written must be known to `scripts/set-version.py`, which fails
  unless each pattern matches its expected count; a new versioned file means a new pattern
  there and a new asset in `.releaserc.json`.
- npm provenance and PyPI attestations name the merge commit, one before the bump the
  artifacts are built from.

## Related
- [[2026-11-29-reference-qlty-plugin-mechanics]] — the Qlty plugin's release assets and the versions set-version.py bumps
- [[2026-12-05-constraint-semantic-release-default-plugins-drag-in-a-vulnerable-npm]] — how the tooling keeps osv-scanner at zero
