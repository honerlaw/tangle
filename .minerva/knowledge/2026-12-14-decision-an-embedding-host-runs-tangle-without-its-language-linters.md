# A host that embeds tangle runs it without the language linters

**Date**: 2026-12-14
**Type**: decision
**Theme**: external-tools
**Summary**: since 3.0 detects languages, the Qlty plugin runs `tangle check --only graph,unused,shape,declarative`, so Qlty's own linter plugins are not duplicated; no `--no-detect` flag exists, because it would be a public, uncited off-switch for detection
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 3 replan; see git history if the worktree has been cleaned up)

## Context
In tangle 3.0, every repository with Rust, Python or TypeScript files runs clippy, rustfmt,
Ruff, ty, Biome and tsc without a config section. The Qlty plugin ran `tangle check ${target}
--format sarif`. Qlty runs those linters through its own plugins, so every Qlty user would have
run them twice, and each run needs a repository install or a network fetch.

## Decision
- The Qlty plugin's script passes `--only graph,unused,shape,declarative`. `--only` already
  selects rule families. When it leaves out `external`, `from_config` plans and fetches no tool,
  and runs neither `external-coverage` nor `external-config`.
- There is no `--no-detect` flag, and no config-level `detect = false`. A detected tool is
  switched off only with `enabled = false` and a reason citing a record. A flag would be a second,
  uncited switch that any CI script could pass.
- Tests that are not about the language linters pass the same `--only`. `baseline` and `sync`
  take no `--only`, so a fixture used with them cites the tool off, the way a repository would.

## Consequences
- Under Qlty, tangle runs only its own rules, even in a repository with `[external]` sections.
  README "Upgrading to 3.0" says so.
- Any other host that embeds tangle for its graph rules uses the same `--only`.

## Related
- [[2026-12-14-reference-language-detection-adoption-in-tryanllm-seekless-lorestrom]] — the detection this keeps out of Qlty
