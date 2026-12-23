# The prebuilt binaries carry no third-party license notices

**Date**: 2026-12-23
**Type**: reference
**Theme**: releases
**Summary**: Release packages hold only tangle's MIT text; notices for linked crates, std and musl absent
**Context**: .minerva/work/2026-12-23-mit-license (see git history if the worktree has been cleaned up)

## Context
The MIT license unit put tangle's own `LICENSE` into every release package. Three independent
reviewers of that unit pointed out what the packages still lack.

## Finding
- Each prebuilt `tangle` binary statically links the third-party crates its build uses from
  `Cargo.lock` (169 crates in the lockfile at 3.1.0), the Rust standard library and, on the
  Linux targets, musl libc.
- All of that code is permissively licensed. At 3.1.0 the lockfile held 103 crates under
  `MIT OR Apache-2.0` and 26 under `MIT`; the rest are Apache-2.0, Zlib, BSD-3-Clause
  (`encoding_rs`), Unicode-3.0 (`unicode-ident`) and Unlicense or CC0 variants. The only GPL and
  LGPL terms are one arm of an `OR`.
- Most of those licenses ask for their copyright and permission notices to accompany binary
  copies. No release asset carries them: the tarballs, npm packages and wheels hold tangle's MIT
  text and nothing else.
- The README's License section says the binaries contain third-party code under its own
  licenses. It does not claim `LICENSE` covers it.
- The linters tangle fetches or runs (checkov, trufflehog, shellcheck and the rest) are separate
  programs that tangle does not redistribute.

## Implications
- Someone redistributing a prebuilt binary gets no notices file to pass along.
- A notices file needs a generator that reads each linked crate's license text, a check that
  keeps it current with `Cargo.lock`, and a place in each package beside `LICENSE`.
- A new dependency whose license has no permissive option would make "MIT" inaccurate for the
  binary. The tally is `cargo metadata --locked` over each package's `license` field.

## Related
- [[2026-12-23-decision-tangle-is-mit-licensed-and-every-package-carries-the-text]] — the license these notices would sit beside
