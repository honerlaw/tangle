# `tangle format` writes exactly what `tangle check` judges for formatting

**Date**: 2026-12-14
**Type**: decision
**Theme**: external-tools
**Summary**: `tangle format [PATHS]` runs Biome, `ruff format` and rustfmt under check's run configs over check's own file set, less files a cited `<tool>/format` exemption covers. rustfmt goes per file through stdin, with the edition `cargo metadata` gives the file's own package and target, because `cargo fmt` cannot take a file list and a named file would pull in its `mod` children. A tool that fails is a failure of the run, never its end.
**Context**: .minerva/work/2026-12-14-format-and-index-access (see git history if the worktree has been cleaned up)

## Context
tangle owned the formatters' versions and configs but could only check formatting. Consumers
wrote their own wrappers: tryanllm's `scripts/format.sh` located tangle's cached Biome by hand,
re-derived the file list, and covered Biome only.

## Decision
- **A subcommand, not `check --fix`.** `check` is a read-only judge: its positional argument is
  the project root, and `--only`, `--format` and baselines do not apply to writing. A `--fix`
  flag would also promise lint autofixes. `tangle format`'s positional arguments are files and
  directories, and the root is `--path`, as in `tangle tools fetch|verify`.
- **The file set is check's:**
  - Biome takes the JS/TS workspace files and Ruff the Python ones. The workspace is
    `Project::files()`: git cached plus others, less tracked files deleted from the working
    tree, less `exclude`.
  - rustfmt takes the files `cargo fmt --all --check` reports, kept only when they are
    workspace files.
  - Markdown, JSON and the like never reach a formatter.
- **Exemptions.** `tangle_core::exempt::file_exemptions` reads cited `[[exemptions]]` globs and
  inline directives for `<tool>/format`. It judges validity as `apply` does, sharing
  `inline_problem`, so an unknown rule invalidates a directive in both. A line-scoped directive
  leaves the whole file alone, because a writer cannot change only nearby lines. The CLI builds
  check's rule set once (`crates/tangle-cli/src/plugins.rs`), both to validate the config and to
  know which rule ids exist.
- **Only what is needed is fetched.** `catalog::ready` is called only for a tool with at least
  one file to format.
- **rustfmt through stdin.**
  - `rustfmt --edition E --config-path F --emit stdout` on stdin prints the bare file and does
    not follow `mod foo;`.
  - The edition comes from `cargo metadata --no-deps`. A file takes the deepest package holding
    it, then that package's deepest target source directory, which is how a target-level
    `edition` (examples, tests) applies.
  - Re-deriving the edition from TOML could disagree with cargo (`edition.workspace`, virtual
    workspaces). A shallower target of another package must not win: a root `build.rs` puts a
    target directory at `""`.
- **Failures don't stop the run.**
  - A fetch error, a missing cargo or a failing `cargo metadata` becomes a failure entry. So
    does a tool exiting non-zero, and so do `error` lines on `cargo fmt --check`'s stderr: a
    parse error beside another file's diff still exits 1 with a diff.
  - The other tools run, every changed file is reported, and the exit code is 2.
  - Config errors are raised before anything is written.

## Implications
- Baselined formatting findings are formatted too. Run `tangle baseline --lower` afterwards.
  tangle's own baseline still holds 8 `biome/format` and `ruff/format` entries that
  `tangle format` would clear.
- Biome's import sorting and Ruff's `I001` are lint or assist, not formatting, so `check` can
  still report them after a format.
- A `.rs` file under no Cargo package is left alone with a note. A file inside a package that no
  module tree reaches is silently not formatted, which matches `cargo fmt`.

## Related
- [[2026-12-14-decision-owned-linters-run-in-hermetic-file-chunks]] — the same chunking and hermetic environment, reused for writing
- [[2026-12-01-decision-permanent-exemptions-cite-a-record-and-must-exempt-something]] — the exemption validity `format` now shares
- [[2026-12-14-decision-useliteralkeys-gives-way-to-tscs-index-signature-flag]] — shipped in the same unit
