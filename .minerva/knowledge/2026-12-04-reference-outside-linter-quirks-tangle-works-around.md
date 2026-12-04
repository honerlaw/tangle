# Outside linter quirks tangle works around

**Date**: 2026-12-04
**Type**: reference
**Theme**: external-tools
**Summary**: Per-tool behaviours that make an outside linter silently lint less or run slower, and tangle's workaround for each
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (phase 4; see git history if the worktree has been cleaned up)

## Context
Phase 4 ran 10 outside linters plus kustomize through tangle, on tangle, seekless and
onerlaw-infra. Several tools quietly checked less than they were handed, or fought the job pool.
Each workaround below lives in `crates/tangle-external/src/outside.rs` or the catalog code.

## Finding
- **osv-scanner** applies the enclosing repository's ignore rules. Inside a nested git worktree
  whose parent ignores `.minerva/worktrees/`, it walks one directory and finds nothing. tangle
  hands it each lockfile by name (`--lockfile=`) instead of a directory.
- **actionlint** reads an `action.yml` handed to it as a workflow and fails with "jobs section is
  missing". It gets workflows only. Action metadata goes to zizmor, and composite `run:` steps go to
  shellcheck, with findings mapped back to the step's line.
- **checkov**:
  - It skips, with no error, a workflow whose `cancel-in-progress` is an expression. See the
    bug entry below.
  - `quiet: true` drops passed checks, which makes passed inputs look unread. tangle's config has
    no `quiet`.
  - Its own runner starts `os.cpu_count()` workers in every job. Six checkov jobs in the pool took
    the cold seekless check from 82 s to 144 s. tangle sets `CHECKOV_PARALLELIZATION_TYPE=none` and
    `CHECKOV_WORKERS_NUMBER=1` per job. trufflehog likewise gets `--concurrency=1`.
  - Its venv must be built with `uv venv --relocatable`. A plain venv built in a temporary
    directory and renamed into the cache kept the temporary path in its scripts' shebangs (exit 126).
- **kustomize** release binaries embed the api/kyaml of their own tag. seekless's trap, where the
  api is newer than the binary, applies only to `go install` builds. kubectl's embedded kustomize,
  read from proxy.golang.org: 1.33 → 5.6.0, 1.34 and 1.35 → 5.7.1, 1.36 and 1.37 → 5.8.1.
- **Checksums.** zizmor, shellcheck and kube-linter publish no checksum file (only sigstore
  bundles). Their 12 artifacts carry tangle's measured sha256 (`checked = "measured"`). trufflehog
  uses `replace` directives, so it has no `go install` fallback.
- **pin-tools.py** uses curl, because python.org's Python ships without a CA bundle and urllib
  failed on every download.
- **tsc** errors on a stale build of a workspace dependency (`dist/`). tangle never builds, so the
  repo builds its dependencies first, as seekless's `typecheck` script does. Two tsconfigs over the
  same `src/` report each error twice; tangle dedupes identical reports.
- **Extensionless shebang scripts** are linted by shellcheck, which infra_lint never did (`*.sh`
  only). Husky's generated `.husky/_/*` hooks then report SC1091, so seekless excludes them.

## Implications
- When a tool reports nothing for an input, suspect the tool before the input. tangle's
  per-input accountability (checkov) and "evaluated nothing" guards exist because of this list.
- Any new tool added to the pool must run single-worker, or the pool must shrink by its share.
- A catalog bump re-checks each item here: a fixed quirk lets its workaround go, and a new
  version can add one.

## Related
- [[2026-12-03-bug-checkov-skips-an-unreadable-workflow-silently]] — the checkov skip in full
- [[2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool]] — the same oversubscription, first seen with ESLint
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — the catalog and strictness these workarounds serve
- [[2026-11-29-pattern-dependency-graph-must-not-depend-on-build-state]] — tsc's stale-`dist/` findings are the build-state dependence the graph avoids
