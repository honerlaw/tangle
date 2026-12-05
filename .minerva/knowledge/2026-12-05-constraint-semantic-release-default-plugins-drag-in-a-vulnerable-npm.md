# semantic-release's default plugins drag in a vulnerable bundled npm; tangle stubs them out

**Date**: 2026-12-05
**Type**: constraint
**Theme**: releases
**Summary**: semantic-release depends on @semantic-release/npm, whose bundled npm fails osv-scanner; npm overrides replace it with throwing stubs
**Context**: .minerva/work/2026-12-05-semantic-release (see git history if the worktree has been cleaned up)

## Context
`tangle check` runs osv-scanner over every lockfile in the repository, with no exemption or
`exclude` allowed for convenience, and osv rule ids are per advisory. Adding semantic-release
put `tools/release/package-lock.json` under that gate.

## Finding
- semantic-release depends on `@semantic-release/npm` and `@semantic-release/github` only
  because they are in its default plugin list (`lib/get-config.js`); it resolves plugins from
  its own directory first. `@semantic-release/npm` installs a full `npm`, whose bundled `tar`,
  `glob` and `minimatch` carried ~24 published advisories that `overrides` cannot reach inside
  a bundle, so osv-scanner could never reach zero.
- `tools/release/package.json` `overrides` replace both with local `file:` stubs in
  `tools/release/stubs/`. With an explicit plugin list in `.releaserc.json` they are never
  loaded; each throws if it is (verified: removing `.releaserc.json` fails the run with
  "@semantic-release/npm is stubbed out…"). The lockfile is 244 packages, `npm audit` 0,
  osv-scanner 0.
- semantic-release 26 requires Node ≥ 26.13; 25.0.9 runs on Node 24, the release jobs' Node.

## Implications
- Using either plugin for real means removing its override and facing the advisories.
- Update the tooling with `cd tools/release && npm install --package-lock-only --ignore-scripts`
  and re-run `tangle check .`; CI runs a clean `npm ci --prefix tools/release` under the release
  job's setup-node so an npm that reads the `file:` override paths differently fails on a PR.

## Related
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — why the osv gate takes no blanket exemption
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — the release flow this tooling serves
