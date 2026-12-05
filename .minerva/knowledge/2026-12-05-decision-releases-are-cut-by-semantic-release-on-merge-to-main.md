# Releases are cut by semantic-release on merge to main and hosted only on GitHub releases

**Date**: 2026-12-05
**Type**: decision
**Theme**: releases
**Summary**: Each push to main asks semantic-release for a version; the same run bumps, tags, builds and uploads GitHub release assets
**Context**: .minerva/work/2026-12-05-semantic-release (see git history if the worktree has been cleaned up)

## Context
Before this, a release was a hand-made `v*` tag that had to match a hand-bumped `Cargo.toml`;
only v0.1.0 was ever cut, so none of the four conventions-engine phases reached the
repositories that pin tangle by version and checksum. The user asked for semantic-release,
"on merge to main or nightly or something", and, mid-ship, to host releases on GitHub instead
of npm and PyPI "so I can keep everything rather contained to the repo".

## Finding
- `.github/workflows/release.yml` runs on every push to `main`. Its `release` job runs
  semantic-release 25.0.9 (`tools/release/`, config `.releaserc.json`): commit-analyzer with
  the conventionalcommits preset plus `releaseRules` making `revert` a patch,
  `@semantic-release/exec` (prepare: `scripts/set-version.py`; publish: `tag` to
  `$GITHUB_OUTPUT`) and `@semantic-release/git` (commits the bump as
  `chore(release): <version> [skip ci]`; core tags and pushes).
- The build matrix and the `github` job run in the **same workflow run**, gated on
  `needs.release.outputs.tag != ''` and checking out that tag: a tag pushed with `GITHUB_TOKEN`
  starts no workflow, so a separate tag-triggered workflow would never fire without a PAT.
- **Hosting is GitHub releases only** — no npm or PyPI registry, account or token. Each release
  carries `tangle-<target>.tar.gz` (Qlty), an npm root package whose optional dependencies
  name each platform package by its release-asset URL, the four platform npm packages, four
  wheels and `SHA256SUMS`. Consumers install by URL: npm and pnpm lockfiles record each URL with
  its sha512 and `os`/`cpu`, so only the matching binary installs; uv locks four
  marker-gated wheel URLs with their sha256.
- Per-merge, not nightly: a merge with no `feat`/`fix`/`perf`/`revert`/breaking commit releases
  nothing, so per-merge is no noisier. Nightly would only add a `schedule:` trigger.
- `workflow_dispatch` with `tag: v<semver>` skips semantic-release and rebuilds and publishes an
  existing tag through the same never-replace upload (see the constraint entry). Tag dispatches
  have their own concurrency group, so a merge cannot cancel one.
- `commits.yml` checks PR titles and non-merge commit subjects against Conventional Commits
  (plus GitHub's `Revert "…"`); advisory until made a required check.

## Implications
- `main` must stay unprotected, or a ruleset must give GitHub Actions a bypass: the release job
  pushes its bump commit with `GITHUB_TOKEN`.
- With the repo's squash default (`COMMIT_OR_PR_TITLE`, body `COMMIT_MESSAGES`), a
  single-commit PR lands its commit's subject, not the PR title, and any commit body's
  `BREAKING CHANGE:` footer counts. Setting the squash default to the PR title makes the title
  alone decide.
- On 0.x a breaking change releases 1.0.0 (semantic-release's default, accepted).
- Every place a version is written must be known to `scripts/set-version.py`, which fails
  unless each pattern matches its expected count (the README's npm URL once, its wheel URLs four
  times) and refuses a version with no PEP 440 form; a new versioned file means a new pattern
  there and a new asset in `.releaserc.json`.
- URL dependencies get no Dependabot bumps; consumers upgrade by editing the version in the
  URLs. A dispatch runs the tag's own scripts, so it can finish only tags cut since this change.

## Related
- [[2026-11-29-reference-qlty-plugin-mechanics]] — the Qlty plugin's release assets and the versions set-version.py bumps
- [[2026-12-05-constraint-semantic-release-default-plugins-drag-in-a-vulnerable-npm]] — how the tooling keeps osv-scanner at zero
- [[2026-12-05-constraint-release-assets-are-never-replaced-and-hidden-from-qlty]] — the upload rules every release run follows
