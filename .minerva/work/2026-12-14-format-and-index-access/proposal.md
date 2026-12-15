# Proposal: format-and-index-access

**Date**: 2026-12-14
**Status**: Shipped (2026-12-14) — as tangle 3.1.0

## Goal

Close two gaps in tangle 3.0.0 that tryanllm's adoption (PR honerlaw/tryanllm#1) hit, and ship them as the next release:

1. **No contradictory forced rules.** tangle never forces two rules that together reject every way of writing the same code. Today, whenever tsc runs, tangle passes `--noPropertyAccessFromIndexSignature` (rejects `env.KEY` on an index-signature type, TS4111), and its Biome profile turns on every stable rule including `lint/complexity/useLiteralKeys` (rejects `env["KEY"]`). Only destructuring passes both.
2. **tangle can write the formatting it checks.** A new write mode runs the formatters tangle owns (Biome, `ruff format`, rustfmt) with the configs tangle writes, over exactly the files whose formatting `tangle check` judges.

## Why

tryanllm's strict-static-analysis adoption had to (a) rewrite `packages/config/src/load-env.ts` to destructure `process.env` because both spellings of a property read fail, and (b) keep `scripts/format.sh`, a shell workaround that locates tangle's cached Biome binary by hand, re-implements the file list (git ls-files cached+others, skip tracked-but-deleted files), and only covers Biome. Every consumer of tangle would have to rewrite both. tangle owns the formatters' versions and configs, so it is the only place that can run them correctly.

## Approach

### 1. useLiteralKeys is off whenever tsc runs

- `crates/tangle-external/src/biome.rs`: a second exclusion list for rules that contradict a flag tangle forces on another tool: `("useLiteralKeys", "contradiction", "contradicts tsc's --noPropertyAccessFromIndexSignature, which tangle forces whenever tsc runs: together they reject both `env.KEY` and `env[\"KEY\"]` on an index signature")`. `biome::config` takes whether tsc runs (the detection-resolved config has an `[external.tsc]` table — configured or detected, and not switched off by a cited `enabled = false`); when it does, `useLiteralKeys` is written `"off"`, else `"error"` as today.
- Both callers pass it: `biome::plan` (run config, via a new `Ctx` field set from the resolved config, never from `--only`, so `check --only biome` writes the same config) and `sync::sync_plan` (synced `biome.jsonc`, so `external-config` and editors agree).
- A unit test ties the two: `TSC_STRICT` contains `--noPropertyAccessFromIndexSignature` iff the contradiction entry exists, so removing the flag later re-enables the rule.
- README "Every stable rule, at error" lists the new exclusion and the condition.

Candidates considered (criteria: (i) never force a contradiction; (ii) keep the most checking — tangle's "strictest coherent setting" (2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle, strict-native-linters goal); (iii) prefer a type-aware signal over a syntactic style rule; (iv) small mechanism):
- **A. Stop forcing `--noPropertyAccessFromIndexSignature`.** Satisfies (i); keeps Biome's rule (also covers `{["b"]: x}` object keys). Loses the type-aware signal that a dotted name on an index-signature type is not a declared key (typo protection; @tsconfig/strictest includes it). Rejected on (iii).
- **B. Exclude `useLiteralKeys` always.** Simplest; but drops the rule in repositories where tsc does not run (JS-only, or tsc switched off with a cited reason), where there is no contradiction. Rejected on (ii).
- **C (picked). Exclude `useLiteralKeys` only when tsc runs.** Keeps the type-aware flag everywhere tsc runs, keeps Biome's rule in repositories where tsc does not run. The switch is repository-wide: files outside every tsc project (scripts, `.js` configs) also lose the rule, an accepted precision loss. Cost: one boolean into `biome::config` and `Ctx`.
- **D. Turn `useLiteralKeys` off only for files inside tsc projects** (Biome `overrides` from each tsconfig's include set). Most precise, but it needs tsconfig include/exclude resolution in the Biome config writer and in the synced `biome.jsonc`. Rejected on (iv); the knowledge entry and README name this precision loss.

### 2. `tangle format [PATHS]...`

A new subcommand, not `tangle check --fix`: `check` is a read-only judge whose positional argument is the project root and whose `--only` / `--format` / baselines do not apply to writing; a `--fix` would also suggest lint autofixes, which this does not do.

```
tangle format [PATHS]... [--path <root>] [--config <file>]
```

- `--path` names the project root (default `.`), as `tangle tools fetch|verify` already do; `--config` as elsewhere. Detection is resolved exactly as `check` resolves it.
- **Tools:** Biome, Ruff, rustfmt — each only when enabled after detection (configured or detected; not switched off). Never ty, clippy, ESLint, tsc or an outside tool. Formatting only: no lint fixes, no Biome assist actions (organizeImports), no Ruff `I001` — so after `tangle format`, `check` may still report import-order and lint findings; the `--help` text and README say so plainly. The help also says the positional arguments are files/directories to format, unlike `check`'s positional project root.
- **Files: exactly what `tangle check` judges for formatting.**
  - Biome: workspace files (`Project::files()`: git `ls-files --cached --others --exclude-standard`, tracked-but-deleted files dropped, tangle `exclude` applied) with Biome's 8 extensions (`js jsx mjs cjs ts tsx mts cts`). So Markdown, JSON, CSS and everything else is never passed.
  - Ruff: workspace `.py` / `.pyi` files.
  - rustfmt: the files `cargo fmt --all --check -- --config-path <run config>` reports per rustfmt root (exactly the check job), kept only when they are workspace files.
  - Minus every file a valid (cited) exemption of `<tool>/format` covers: a `[[exemptions]]` glob, or a valid inline `tangle: allow` / `allow-file` directive naming it in that file (the whole file is skipped — conservative). `tangle_core::exempt::file_exemptions` answers this with the same validity `exempt::apply` uses (a shared `inline_problem`: no rule, an unknown rule, or no cited reason invalidates a directive; an `[[exemptions]]` entry naming an unknown rule is the same error check raises). The CLI builds check's rule set once, in `crates/tangle-cli/src/plugins.rs` (moved out of `main.rs`, which also breaks a `tangle ↔ tangle::format` cycle), both to validate the config and to know which rule ids exist.
- **PATHS:** each resolved against the current directory to a root-relative path. A file selects itself; a directory selects the workspace files under it; the candidates above are intersected with the selection. A named file that no tool would format is left untouched with one stderr note ("not formatted: `tangle check` does not judge its formatting"). A path that does not exist is an error (exit 2).
- **Fetch only what is needed:** `catalog::ready(tool)` is called only for a tool with at least one file to format, so a Python-only run never fetches Biome. rustfmt runs from the repository's toolchain, as in check (verified the same way via `install::cargo`).
- **Runs:**
  - Biome: `biome format --write --config-path=<run config> --no-errors-on-unmatched -- <files>` in 500-file chunks (E2BIG; same run config `check` uses).
  - Ruff: `ruff format --config <run config> -- <files>` in 2000-file chunks.
  - rustfmt: per file, the file's text on stdin to `rustfmt --edition <E> --config-path <run config> --emit stdout`, written back when it differs — so a named `main.rs` never pulls in its `mod` children. The edition is cargo's, never re-derived from TOML: `cargo metadata --no-deps --format-version 1` per rustfmt root (cargo resolves `edition.workspace = true`, virtual workspaces and per-package editions), and a file takes the deepest package holding it, then that package's deepest target source directory (so `examples/`, `tests/` and custom `[[bin]] path` targets keep a target-level `edition`, and a root package's `build.rs` never lends its edition to a member's files), else the package's own. A `.rs` file under no Cargo package is left alone with a note. A file under no package is not a rustfmt candidate (cargo fmt never reported it). An integration test pins that stdin `--emit stdout` output is the bare file (no header).
  - The same environment scrub as check's hermetic jobs (`BIOME_*`, `RUFF_*`, `RUSTFLAGS`, …).
- **Output / exit:** one `formatted <path>` line per file whose bytes changed, then `tangle: formatted N files (biome a, ruff b, rustfmt c)`; exit 0. Config errors are raised before anything is written. Everything else that goes wrong with a tool is a failure of the run, never its end: a fetch error, a missing cargo, a failing `cargo metadata`, a tool exiting non-zero, and `error` lines on `cargo fmt --check`'s stderr (a parse error beside another file's diff still exits 1 with a diff). The other tools run, every changed file is reported, and the exit code is 2.
- **Docs:** clap help for the subcommand and every argument; README Usage block line, plus a "Formatting" subsection under Native linters stating the file set, exemptions, paths, fetch behaviour and what it does not do.

### Release

Commit type `feat:` → **3.1.0** by semantic-release on merge (`.releaserc.json`; 2026-12-05-decision-releases-are-cut-by-semantic-release-on-merge-to-main). Not a major: no config key, CLI argument or output changes; the only behaviour change to `check` removes `biome/lint/complexity/useLiteralKeys` findings in repositories where tsc runs. A repository whose exact baseline holds such entries sees them as stale and runs `tangle baseline --lower` once; the README notes this next to the exclusion and in an "Upgrading to 3.1" note beside the existing "Upgrading to N.0" sections, and the PR body carries it for the release notes. Precedent: rule changes that fail repositories shipped as minors (0.3.0, 0.4.0).

### Out of scope

Changing tryanllm. Follow-up unit there (named in the final report, not started): raise tangle to 3.1.0, replace `scripts/format.sh` with `tangle format`, and simplify `packages/config/src/load-env.ts` back to property reads now that the destructuring workaround is unnecessary.

## Success criteria

1. With tsc enabled (detected or configured), the Biome run config and the synced `biome.jsonc` set `useLiteralKeys` to `"off"`; with no tsc (no tsconfig, or tsc switched off with a cited reason) it is `"error"`. Unit tests in `biome.rs` / `sync.rs`, and a unit test that `TSC_STRICT` contains `--noPropertyAccessFromIndexSignature` iff the contradiction exclusion exists.
2. Regression test (integration, `TANGLE_FETCH_TESTS=1`, real tsc from npm and the pinned Biome): in a TypeScript fixture reading an index-signature property, `tangle check --only tsc,biome` reports no finding for `values["KEY"]` from either tool, and reports `tsc/TS4111` for `values.KEY` (the flag is still forced); in a JavaScript-only fixture without tsc, `values["key"]` is reported as `biome/lint/complexity/useLiteralKeys`.
3. `tangle format` exists; `tangle format --help` documents PATHS (files/directories, unlike `check`'s root), `--path` and `--config`, and that import order and lint fixes are not applied; README Usage lists it, a Formatting subsection documents the file set, exemptions, paths and fetch behaviour, and an "Upgrading to 3.1" note covers stale `useLiteralKeys` baseline entries.
4. Integration tests for `tangle format`:
   a. unformatted `.ts`, `.py` and `.rs` files become formatted: afterwards `tangle check --only biome,ruff,rustfmt` reports no `*/format` finding;
   b. a Markdown and a JSON file are byte-identical afterwards;
   c. a tracked file deleted from the working tree causes no error and is not recreated;
   d. with PATHS, only the named files (or files under a named directory) change; another unformatted file is unchanged; a named Rust file's unformatted `mod` child is unchanged; a crate with a non-2015 edition inherited through `edition.workspace = true` formats exactly as `cargo fmt` would (no `*/format` finding afterwards);
   e. a file under a cited `biome/format` `[[exemptions]]` glob, and a file carrying a valid inline `tangle: allow-file biome/format` directive, are left unformatted;
   f. with an empty `TANGLE_CACHE` and Ruff supplied, formatting only Python files leaves no Biome in the cache.
   Biome/Ruff tests are gated on `TANGLE_FETCH_TESTS=1` like the existing owned-tool tests; rustfmt tests on cargo fmt being installed.
5. A knowledge entry records the decision for gap 1 (approach C, the rejected alternatives A/B/D, the repository-wide precision loss, and the invariant).
6. `cargo test --workspace`, `TANGLE_FETCH_TESTS=1 cargo test --workspace` and `tangle check .` pass locally; CI is green; the PR title and squash commit use `feat:` with no `!` and no `BREAKING CHANGE:` footer (post-merge check: semantic-release tags v3.1.0).

## Open Questions

None.

## Follow-up (not started)

A tryanllm unit: raise tangle to 3.1.0, replace `scripts/format.sh` with `tangle format`, and
simplify `packages/config/src/load-env.ts` back to `env["KEY"]` reads.
