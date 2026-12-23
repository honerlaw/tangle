# A repository's cargo config can replace clippy, rustfmt and clippy's config

**Date**: 2026-12-23
**Type**: constraint
**Theme**: external-tools
**Summary**: A cargo alias or forced env replaces clippy, rustfmt or clippy.toml, and tangle reports 0 findings
**Context**: .minerva/work/2026-12-23-docs-site (see git history if the worktree has been cleaned up)

## Context
tangle runs `cargo clippy` and `cargo fmt` from the repository's toolchain. Verifying the
documentation against the 3.1.0 binary showed that `.cargo/config.toml` can redirect both.

## Finding
- `[alias] fmt = [...]` or `[alias] clippy = [...]` makes cargo run the repository's own command
  instead. tangle reported 0 findings and exit 0 while that command ran.
- `[env] CLIPPY_CONF_DIR` with `force = true` overrides the variable tangle sets, so clippy reads
  another `clippy.toml` and findings disappear. Without `force` it does not.
- `RUSTFLAGS` and the `CLIPPY_*` variables tangle clears come from the environment; clearing them
  does nothing about cargo's own config.

## Implications
- "Strict by tangle" does not hold for clippy and rustfmt in a repository that sets either.
- The documentation site states both. The engine neither prevents nor reports them.

## Related
- [[2026-12-23-pattern-universal-claims-in-docs-fail-against-the-binary]] — how it was found
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — the strictness this gets around
