# Language detection adopted in tryanllm, seekless and lorestrom

**Date**: 2026-12-14
**Type**: reference
**Theme**: adoption
**Summary**: under tangle 3.0 detection, tryanllm and lorestrom drop their native-tool roots (0 and +1 findings); seekless keeps `[external.tsc] projects` because detection by filename picks tsconfigs its typecheck never runs and misses `tsconfig.test.json`; a detected run is as fast as the equivalent explicit config (−1.2%)
**Context**: .minerva/work/2026-12-14-strict-native-linters (phase 3; see git history if the worktree has been cleaned up)

## Context
Phase 3's adoption criterion: on scratch copies of the three repositories, remove the
`[external]` roots for the native tools and let detection choose. Sections that only carry
facts (Biome and Ruff `format`, `rule-options`) stay. Each copy is checked with the 3.0 build,
then re-baselined; `check` must exit 0 and `sync --check` must be clean.

## Results

| Repository | Removed | Detection chose | Change in findings | Accepted after |
| --- | --- | --- | --- | --- |
| tryanllm | `[external.tsc] projects` | the same two tsconfigs | 0 | 141 |
| lorestrom | `[external.tsc] projects` (which left out `apps/app`) | adds `apps/app` and `tooling` | +1 (`tsc/TS4111` in `apps/app`) | 5,458 |
| seekless | `[external.ty] roots` | ty at `packages/pipeline` | net +87 accepted, after excluding `infra/lint/fixtures/**` | 122,836 |

- seekless keeps `[external.tsc] projects`. Detection's tsc rule is "every `tsconfig.json`
  except a solution-style one":
  - it took the root Expo `tsconfig.json`, which has no `include`, so it checks the whole
    repository and reports about 4,900 `TS2307` it cannot resolve;
  - it took generated contract code, `videos/`, and `infra/mcp-gateway/containers`, a package
    outside the npm workspace that only its own workflow installs;
  - it missed `packages/{api,common}/tsconfig.test.json`.

  Which projects a repository typechecks is its own project shape, a non-goal of the unit. The
  override is the repository's fact.
- seekless's `infra/lint/pyproject.toml` pins tools. Its only Python file is a deliberately bad
  fixture for its infra linters' tests, and as a ty root it needs a venv. Detection gives ty a
  root only for a project that holds Python files of its own. The fixtures are excluded, as
  tangle excludes its own.
- All three: `check` exits 0, `sync --check` is clean, and no run error.

## Performance
- On the seekless scratch copy, a warm `tangle check`: the detected config against an explicit
  config naming exactly the tools and roots detection chose.
- 5 alternating pairs, release build, load 17–31.
- Median 15.22 s detected and 15.41 s explicit (−1.2%). Reading `Cargo.toml` and `tsconfig.json`
  costs nothing measurable.

## tangle itself
- No `[external]` section is needed for its native tools. `[external.clippy]` was dropped;
  `[external.rustfmt.style] max_width = 120` stays as a fact.
- Detection added Ruff, ty and Biome over its scripts: 312 findings were baselined (758 in all).
- `.minerva/work/**` joined `exclude`: work-unit scripts are frozen records.

## Related
- [[2026-12-14-reference-strict-tsc-adoption-in-tryanllm-seekless-lorestrom]] — phase 2's tsc adoption, whose project lists phase 3 removed or kept
- [[2026-12-14-decision-an-embedding-host-runs-tangle-without-its-language-linters]] — why the Qlty plugin does not detect
