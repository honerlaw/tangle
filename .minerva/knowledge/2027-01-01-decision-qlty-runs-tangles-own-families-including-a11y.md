# Under Qlty, tangle runs its own rule families, `a11y` included

**Date**: 2027-01-01
**Type**: decision
**Theme**: qlty-integration
**Summary**: The Qlty plugin runs `tangle check --only graph,unused,shape,a11y,declarative`
**Context**: .minerva/work/2026-12-31-react-native-a11y-rules (see git history if the worktree has been cleaned up)

## Context
Since 3.0, the Qlty plugin (`qlty/plugins/linters/tangle/plugin.toml`) runs only tangle's own rules, because Qlty runs the language and outside linters through its own plugins. 7.0 adds a new family of tangle's own rules, `a11y`.

## Finding
The plugin's command is `tangle check . --only graph,unused,shape,a11y,declarative --format sarif`. The principle is unchanged: leave out only what Qlty's own plugins already run. The `a11y` rules overlap with no Qlty linter. `crates/tangle-cli/tests/detect_outside.rs` runs the same list as "Qlty's plugin runs exactly this". `scripts/set-version.py` moves the plugin's pinned `latest_version` and `known_good_version` with each release, so the plugin never sends `--only a11y` to a tangle older than 7.0.

## Implications
A new family of tangle's own rules joins this list, the docs that quote it (`docs/src/qlty.md`, `docs/src/how-a-run-executes.md`, the README's Qlty section) and that test. The historical upgrade notes for 3.0 keep the old list.

## Related
- [[2026-12-14-decision-an-embedding-host-runs-tangle-without-its-language-linters]] — supersedes: same principle, the command now includes `a11y`
- [[2026-11-29-reference-qlty-plugin-mechanics]] — how the plugin definition is read
