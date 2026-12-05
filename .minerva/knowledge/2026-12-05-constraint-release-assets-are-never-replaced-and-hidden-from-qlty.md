# Release assets are never replaced, uploaded in dependency order, and hidden from Qlty by content type

**Date**: 2026-12-05
**Type**: constraint
**Theme**: releases
**Summary**: Uploaded assets are pinned by consumer lockfiles; npm root goes last; non-binary assets carry types Qlty skips
**Context**: .minerva/work/2026-12-05-semantic-release (see git history if the worktree has been cleaned up)

## Context
Once tangle's npm packages and wheels became GitHub release assets installed by URL, three
facts constrained how `scripts/release-assets.sh` may upload them. Each was checked during the
unit (a Skeptic review reproduced them with npm 11, pnpm 10, uv 0.10 and Qlty's source).

## Finding
- **Consumer lockfiles pin each asset's hash**, and a rebuild need not be byte-identical, so an
  asset in state `uploaded` is never replaced: a re-run or `tag` dispatch downloads it over the
  local copy and uploads only what is missing. An asset in any other state (an interrupted
  upload) was never downloadable, so it is deleted and re-uploaded — otherwise a fresh upload
  under its name gets 422 `already_exists` forever. `SHA256SUMS` is written last, once every
  asset is uploaded, so a published one never changes.
- **npm silently drops an optional URL dependency that 404s**: `npm install` exits 0 and
  writes a lockfile missing that platform, which later fails `npm ci` on it. So every platform
  npm package (and the tarballs and wheels) is uploaded before the root package, and the root is
  not uploaded while any platform package is missing.
- **Qlty has no asset-name filter** (`qlty-check/src/tool/github.rs`): it takes the first asset
  whose content type is an archive type (octet-stream, gzip, x-gtar, x-xz, zip, three Windows
  types) and whose name holds an OS and a CPU token (`x64` counts). Wheel filenames must carry
  platform tags. So `.tgz` is uploaded as `application/x-npm-tarball` and `.whl` as
  `application/x-wheel+zip` through the REST endpoint (`gh release upload` cannot set a type:
  it would label them x-gtar and octet-stream), and the run ends by asserting the four
  `tangle-<target>.tar.gz` are the only assets Qlty would consider. Probed on a throwaway draft
  release: GitHub stores the uploader's content type verbatim, and lists assets by name, not
  upload order, so upload order cannot steer Qlty. Downloads are served as octet-stream after a
  302, which npm, pnpm and uv ignore.

## Implications
- Never switch these uploads to `gh release upload --clobber`, and never delete an uploaded asset
  to "fix" it: consumers that locked it would break.
- A new asset kind needs a content type in `asset_type` and, if it is platform-named, one Qlty
  does not accept; `release-assets.sh --check-types` (run by `scripts/package-smoke.sh` in CI)
  catches a mapping that lets Qlty see it.
- If the final assertion fails because of an asset added by hand, delete it and re-run. A
  package asset is never deleted to satisfy it: a relabelled one is a choice between Qlty and the
  consumers that pinned it, for a human to make.
- The `github` job runs in a per-tag concurrency group, so two runs never upload one tag at once.
- A release created for a pre-release, or for an older tag a dispatch finishes, is not marked
  "Latest".

## Related
- [[2026-11-29-reference-qlty-plugin-mechanics]] — Qlty's release-asset selection
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — the release flow these uploads serve
