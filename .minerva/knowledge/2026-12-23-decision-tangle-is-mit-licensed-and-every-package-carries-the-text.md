# tangle is MIT licensed, and every release package carries the text

**Date**: 2026-12-23
**Type**: decision
**Theme**: releases
**Summary**: MIT `LICENSE` ships in every tarball, npm package and wheel; a `files` check holds it
**Context**: .minerva/work/2026-12-23-mit-license (see git history if the worktree has been cleaned up)

## Context
`Cargo.toml`, the npm `package.json` and `scripts/package.py` had declared `MIT` since the first
release, but the repository had no license file (GitHub reported none) and no release artifact
carried the text, so nobody actually held a grant. The user asked for MIT "or something" that
lets anyone, companies included, use tangle.

## Finding
- **MIT only.** Apache-2.0 and dual `MIT OR Apache-2.0` were rejected: both add a patent grant
  nobody asked for and change the SPDX identifier published packages already declare. The sole
  human author can still add Apache-2.0 as an alternative for later versions. When it was chosen,
  all 169 third-party crates in `Cargo.lock` offered a permissive license option.
- **`LICENSE`** at the root is the canonical MIT text, `Copyright (c) 2026 Derek Honerlaw`.
- **npm**: `package.py` writes `LICENSE` into the platform and root package directories. npm packs
  a `LICENSE` file whatever `"files"` lists, so that is the whole change.
- **Wheel**: the file is `<dist>-<version>.dist-info/LICENSE`, with no `License-File` header.
  That header exists only from core Metadata 2.4, and the wheel stays on `Metadata-Version: 2.1`
  with `License: MIT`, so nothing an installer parses changed. RECORD is built from the file
  list and records it.
- **Tarball**: `release.yml`'s Package step copies `LICENSE` beside the binary and archives both,
  only when the checked-out tree has one (see the related constraint).
- **`package.py` exits** when the root `LICENSE` is missing.
- **Shipped as `fix:`**, so the first release after v3.1.0 carries it. Earlier releases keep
  their packages unchanged.

## Implications
- `scripts/package-smoke.sh` fails, naming the package, when the installed root npm package, the
  platform package or the wheel lacks a `LICENSE` identical to the root one. Nothing in CI builds
  the tarball: the `license-is-at-the-root` check in `tangle.toml` holds the file's name and
  place instead, because the tarball step skips a missing `LICENSE` silently.
- Renaming or moving `LICENSE` means changing `package.py`, the Package step and that check
  together.
- To check a tarball built on a Mac, set `COPYFILE_DISABLE=1` and list it with Python's
  `tarfile`: bsdtar adds `._<name>` members for files with extended attributes and `tar -tzf`
  hides them. Runner-built tarballs (v3.1.0, macOS and Linux) hold only `tangle`.
- The license covers tangle's own code. What else a binary contains is in the related reference.

## Related
- [[2026-12-23-constraint-a-tag-dispatch-runs-mains-workflow-against-the-tags-tree]] — why the tarball step tests for the file
- [[2026-12-23-reference-prebuilt-binaries-carry-no-third-party-license-notices]] — what the license does not cover
- [[2026-12-23-reference-cognitive-complexity-reimplements-sonarjs-behaviour-without-its-source]] — the provenance fact checked before granting MIT
- [[2026-12-05-constraint-release-assets-are-never-replaced-and-hidden-from-qlty]] — why earlier releases never gain the file
- [[2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main]] — why the commit type decided whether packages carry it
