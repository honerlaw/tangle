# How a Qlty plugin is defined, installed, discovered and run

**Date**: 2026-11-29
**Type**: reference
**Theme**: qlty-integration
**Summary**: Qlty plugin facts from its source: whole-repo target, caching, PATH, sources, release assets
**Context**: .minerva/work/2026-11-29-tangle-analyzer (see git history if the worktree has been cleaned up)

## Context
Qlty's docs do not document whole-project plugins, caching defaults or source layout. These
facts were read from qlty's source (`qlty-config/src/config/plugin.rs`, `sources/source.rs`,
`qlty-check/src/tool/{tool_builder,github}.rs`, main branch, Nov 2026) and verified with
qlty 0.674.0 where noted.

## Finding
- **Whole-repo run**: `target = { type = "literal", path = "." }`, `batch = false` — the same
  shape as Qlty's checkov and trivy plugins. Target types: `file`, `parent_with`, `literal`, `parent`.
- **Caching**: driver `cache_results` defaults to `false`; leave it unset for cross-file analysis.
- **Output**: `output_format = "sarif"` (the default format) needs no custom parser;
  `success_codes = [0, 1]` lets findings exit 1.
- **Install**: `releases = [...]` → GitHub release download; else `runtime`; else `downloads`;
  else a NullTool that runs the binary from PATH. Qlty does **not** pass the caller's PATH to
  plugins — add `[[plugins.definitions.<name>.environment]] name = "PATH", list = ["${env.PATH}"]`
  when relying on a PATH binary (verified).
- **Release assets**: Qlty picks the first asset whose name contains the OS (`linux`, `macos`/`darwin`)
  and CPU (`x86_64`/`amd64`…, `aarch64`/`arm64`…) among allowed content types (octet-stream, gzip,
  x-gtar, x-xz, zip). A per-asset `*.sha256` file matches too — never upload one.
- **Sources**: plugin definitions are discovered at `*/plugins/linters/*/plugin.toml` (and
  `plugins/linters/*/plugin.toml`, `linters/*/plugin.toml`, `*/linters/*/plugin.toml`);
  `[[source]]` takes `repository` + `tag`/`branch`, or `directory` for a local source.
- **Severity**: SARIF `error` shows as Qlty `high`; Qlty reports column 1 of the line.

## Implications
- tangle's plugin lives at `qlty/plugins/linters/tangle/plugin.toml`, so this repository is itself
  a usable Qlty source.
- Unauthenticated release download requires the repository (or a release mirror) to be public.

## Related
- [[2026-11-29-constraint-qlty-diff-mode-hides-cross-file-findings]] — diff-mode consequence
