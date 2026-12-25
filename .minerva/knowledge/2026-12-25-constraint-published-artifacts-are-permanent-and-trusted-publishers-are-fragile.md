# Published artifacts are permanent, and trusted publishers fail only at publish time

**Date**: 2026-12-25
**Type**: constraint
**Theme**: releases
**Summary**: Publish jobs skip what exists, npm root goes last, one npm tag at a time; unused npm publishers expire
**Context**: .minerva/work/2026-12-23-publish-to-npm-and-pypi (see git history if the worktree has been cleaned up)

## Context
Moving to npm and PyPI kept the never-replace rule of the 2026-12-05 upload constraint and dropped
its package-asset half. The registry facts below come from npm's, PyPI's and GitHub's documentation
and from local tests in December 2026.

## Finding
**Never replace.**
- Consumer lockfiles pin each artifact's hash, a rebuild need not be byte-identical, and neither
  registry accepts a version twice. `scripts/publish-npm.sh` skips a version the registry has and
  treats npm's "cannot publish over" as already published, because a lookup can lag behind a
  publish. Any lookup failure other than E404 stops the run. PyPI uses `skip-existing`.
- `scripts/release-assets.sh` keeps an asset in state `uploaded`, deletes and re-uploads an
  unfinished one (it would otherwise return 422 forever), and writes `SHA256SUMS` last.
- npm silently skips an optional dependency it cannot find, so the four platform packages are
  published before the root.

**Dist-tags.** `latest` never moves back: an older version goes under `previous`, a pre-release under
`next`. The script reads `latest` and then publishes, so the npm job has one concurrency group for
all tags. GitHub's `concurrency.queue` would stop a third tag cancelling the waiting one, but the
actionlint tangle pins rejects the key. A GitHub release for a pre-release or an older tag is not
marked "Latest".

**Trusted publishers.**
- npm registers one only for a package that exists, so a new package needs a first publish by hand.
- npm does not check one when it is saved, and expires a new one that has not published in 2 days.
- npm allows only staged publishing unless it is registered with `--allow-publish`.
- npm's documentation gives both one and ten as the limit per package.
- A PyPI pending publisher creates the project on first upload and does not reserve its name.

**Qlty** has no asset-name filter: it takes the first asset with an archive content type and an OS
and CPU in its name. The upload ends by asserting the four tarballs are the only such assets.

**Shell.** npm offers its 2FA prompt only when stdout is a terminal, so the publish script pipes only
stderr. npm reads a relative `a/b.tgz` as a GitHub repository, so package paths are absolute.

## Implications
- Never delete or overwrite a published artifact to fix a release; cut a new version.
- Renaming `release.yml`, the `release` environment or the repository breaks publishing until all
  six trusted publishers are updated.
- A new platform needs a hand-made first npm publish and its own trusted publisher before the first
  release that includes it.
- A new GitHub asset must not look like a Qlty download; `release-assets.sh --check-types` checks it.

## Related
- [[2026-12-05-constraint-release-assets-are-never-replaced-and-hidden-from-qlty]] — supersedes: packages are no longer release assets; the rules that still hold are restated here
- [[2026-12-25-decision-npm-and-pypi-are-the-install-path-and-github-holds-only-binaries]] — the release flow these rules serve
- [[2026-11-29-reference-qlty-plugin-mechanics]] — how Qlty chooses a release asset
