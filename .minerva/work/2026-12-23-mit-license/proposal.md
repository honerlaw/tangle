# Proposal: mit-license

**Date**: 2026-12-23
**Status**: Shipped (2026-12-23)

## Goal

tangle is MIT licensed in fact, not only in metadata:
- a `LICENSE` file at the repository root holding the MIT text, which GitHub detects;
- a README `## License` section;
- every release artifact from the next release on carries the license text: the four `tangle-<target>.tar.gz`, the five npm packages (`@onerlaw/tangle` and four platform packages) and the four wheels.

## Why

- The repository is public and has no license file (`gh repo view --json licenseInfo` is null). Without one, default copyright applies and nobody has permission to use, copy, modify or redistribute tangle, although `Cargo.toml`, the npm `package.json` and `scripts/package.py` already declare `MIT`. An SPDX identifier in a manifest is not the grant text, and no release artifact carries that text.
- The user asked: "add a MIT license or something so that anyone can use this (companies, individuals, etc). If MIT doesn't reflect it, then add a different one that better and is more accurate".
- MIT reflects it and is accurate:
  - it permits any use, including commercial, by anyone;
  - the sole human author in git history is Derek Honerlaw (the other author is `github-actions[bot]`), and the first commit is dated 2026-11-29;
  - every third-party crate in `Cargo.lock` has a permissive license option and none is copyleft-only (success criterion 8 re-checks this on the unit's tree);
  - the repository vendors no third-party source files. Two places follow outside work without copying it:
    - `crates/tangle-shape/src/cognitive/` reimplements, in Rust over tree-sitter, the scoring behaviour of `eslint-plugin-sonarjs` 4.2.2's cognitive-complexity rule, and was written after reading that rule's source (`.minerva/knowledge/2026-12-13-decision-cognitive-complexity-follows-sonarjs-per-function-model.md`). That plugin is not MIT: its files carry a Sonar Source-Available License v1 header and its `package.json` says `LGPL-3.0-only`. A comparison made for this unit took every identifier of eight or more characters and every comment line in upstream `cjs/S3776/rule.js`, `cjs/helpers/jsx.js` and `cjs/helpers/location.js`, and looked for them in `score.rs` and `mod.rs`. It found no shared comment line, and no shared identifier beyond ordinary words, `SonarQube`, and the two upstream function names tangle's doc comments cite (`getMainFunctionTokenLocation`, `flattenJsxShortCircuitNodes`). Two independent reviewers who read both sides also saw no copied code.
    - `crates/tangle-shape/tests/fixtures/cognitive/parity.tsx` holds two short test functions its comments call "the whitepaper's" examples (SonarSource's cognitive-complexity paper). It is a test fixture and ships in no release artifact.

    The manifests and published packages already declare MIT, so the license text adds no new claim about these files. This is recorded as fact, not as legal advice, and is reported to the user.

## Approach

MIT only, as the manifests already declare. Rejected: Apache-2.0 only, and dual `MIT OR Apache-2.0`. Both add a patent grant nobody asked for, at the cost of changing the SPDX identifier published packages declare, plus extra files and obligations. The sole author can still add Apache-2.0 as an alternative for later versions.

The branch is cut from a freshly fetched `origin/main` (3.1.0).

1. **`LICENSE`** at the repo root: the canonical MIT text verbatim, opening `MIT License`, then `Copyright (c) 2026 Derek Honerlaw`. The manifests' `MIT` declarations are unchanged.
2. **`README.md`**: a new final `## License` section saying that
   - tangle's own source code is released under the MIT License, linking `LICENSE`, and the packages of every release newer than v3.1.0 carry that text (by version, not by date: a later dispatch of an older tag publishes that tag's packages as they were);
   - the prebuilt binaries also contain third-party code (Rust crates, the Rust standard library and, on Linux, musl libc), each under its own license;
   - the linters tangle fetches or runs are separate programs under their own licenses.
3. **`scripts/package.py`**:
   - `npm_platform` and `npm_root` copy the root `LICENSE` into the package directory, so `npm pack` includes it (npm always packs a `LICENSE` file whatever `"files"` says).
   - `wheel` adds the file `<dist>-<version>.dist-info/LICENSE` and no metadata header: `License-File` is only defined from core Metadata 2.4, and `Metadata-Version: 2.1` and `License: MIT` stay as they are, so nothing an installer parses changes. RECORD is built from the file list, so it records the new file with its sha256.
   - If the root `LICENSE` is missing, `package.py` exits with an error naming it.
   - `tangle-baseline.json` holds this file's Ruff findings at exact counts (`PTH118`, `PTH123`, `D103`, `ANN001`, `ANN201`, `E501`). The new code adds no finding: it uses `pathlib`, annotates and documents any new function, and keeps lines within Ruff's limit. The baseline is not raised.
4. **`.github/workflows/release.yml`, "Package" step**: the step tests for a root `LICENSE` in the checked-out tag. If present, it is copied beside the built binary and the archive holds `tangle` and `LICENSE` at its root. If absent, the archive holds only `tangle`, as today. The test matters because a `workflow_dispatch` with a `tag` runs this workflow file against an older tag's tree, which has no `LICENSE` (and whose own `package.py` copies none), and that dispatch is the documented way to finish a failed release.
5. **`scripts/package-smoke.sh`** (CI runs it on every pull request): assert that the installed `@onerlaw/tangle` package, the installed platform package and the installed wheel's `.dist-info` each hold a `LICENSE` byte-identical to the root one.
6. **`tangle.toml`**: a `files` check, `license-is-at-the-root`, requires `LICENSE` at the repository root. Added in review: the Package step skips a missing `LICENSE` so that older tags still build, which means a renamed or deleted file would ship tarballs without it and fail nothing in `release.yml`. The check fails `tangle check .` on the pull request instead.
7. **Release**: the implementing commit's subject and the pull request title both use `fix:`, so whichever GitHub's squash default lands on `main`, semantic-release cuts a patch release whose assets carry the license. Published assets are never replaced, so earlier releases keep their packages as they are.

Not in this unit:
- A third-party notices file for the code statically linked into the prebuilt binaries. Those licenses ask for their notices to accompany binary copies, and no release asset carries them: a present gap, not an enhancement. Closing it needs a generator, a CI freshness check and a packaging change of its own.
- Per-file license headers.
- Any change to the SPDX identifier the manifests declare.

## Success criteria

1. `LICENSE` exists at the repo root. Its first line is `MIT License`, its copyright line is `Copyright (c) 2026 Derek Honerlaw`, and the rest is the canonical MIT permission notice, condition and warranty disclaimer, word for word.
2. `Cargo.toml` `[workspace.package]`, `packaging/npm/tangle/package.json` and `scripts/package.py` each still declare `MIT`; the diff does not touch those declarations.
3. `README.md` ends with a `## License` section that names MIT, links `LICENSE`, and says the prebuilt binaries also contain third-party code under its own licenses.
4. `scripts/package-smoke.sh target/debug/tangle <this machine's rust target>` passes. With the `LICENSE` copy removed from any one of `npm_platform`, `npm_root` or `wheel` in `package.py`, it fails.
5. A wheel written by `scripts/package.py wheel` contains `<dist>-<version>.dist-info/LICENSE` byte-identical to the root file, its RECORD lists that path with the sha256 of those bytes, and its METADATA still has `Metadata-Version: 2.1` and `License: MIT` and has no `License-File` line. Run from a tree with no root `LICENSE`, `package.py wheel` exits non-zero with a message naming `LICENSE`.
6. The Package step's tar commands, copied exactly from `release.yml` and run locally against a built binary with `COPYFILE_DISABLE=1` (a developer Mac's bsdtar otherwise adds `._` entries for files with extended attributes; the runner-built v3.1.0 macOS tarball has none), produce an archive whose member list, read with Python's `tarfile`, is exactly `tangle` and `LICENSE` when the root `LICENSE` is present, and exactly `tangle` when it is absent.
7. `cargo test --workspace --locked` passes and `cargo run --locked --bin tangle -- check .` exits 0, with `tangle-baseline.json` unchanged.
8. A license tally over `cargo metadata --locked` on the unit's tree shows no third-party crate whose license expression lacks a permissive option (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, 0BSD, Unlicense, CC0 or BSL-1.0).

## Open Questions

- Third-party notices (see "Not in this unit") are reported to the user as suggested follow-up work, and recorded as a standing fact in `.minerva/knowledge/2026-12-23-reference-prebuilt-binaries-carry-no-third-party-license-notices.md`.
- GitHub's license detection (`licenseInfo` = MIT) and the license's presence in the first release's assets can only be observed after merge, so they are checked then, not by a success criterion. The same goes for Qlty extracting a tarball that holds a second file beside the binary (`strip_components = 0`; no failure is expected).
