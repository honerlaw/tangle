---
name: docs-sync
description: Keeps the documentation site (docs/src) and README.md in step with the code. ALWAYS run this after any code change in this repository, before committing or reporting the change as done - rules, CLI flags, config keys, defaults, linters, the tool catalog, detection, exemptions, baselines, language analysis, output, exit codes, the Qlty plugin, packaging. Run it for refactors and bug fixes too; it ends quickly when nothing a user can observe changed. Skip only when the diff touches no code or config (docs-only or .minerva-only changes).
---

# docs-sync

The site at https://honerlaw.github.io/tangle/ is an mdBook built from `docs/src`. `README.md`
covers the same ground and stays whole: tangle's own error messages cite its sections. A change
to behaviour updates both, in the same pull request as the code.

## 1. Find what changed for a user

Read the whole change, uncommitted work and new files included:

```sh
git status --short
git diff "$(git merge-base origin/main HEAD)"
```

List each change a user could observe: a rule, flag, config key, default, threshold, exit code,
message, supported tool or version, file read or written, command run, network access, or the
step at which something happens. A bug fix often changes one of these.

If the list is empty, say "docs-sync: no user-visible change" and stop.

## 2. Find every page that says it

Start from this map, then search, because one fact often appears on several pages:

| Code | Pages under `docs/src` |
|---|---|
| `crates/tangle-cli/src/`, `crates/tangle-core/src/output.rs` | `cli.md`, `how-a-run-executes.md` |
| `import.rs`, `import_doc.rs` in `crates/tangle-cli/src/`; `crates/tangle-external/src/import/` | `importing.md` |
| `format.rs` in `crates/tangle-cli/src/` and `crates/tangle-external/src/` | `linters/formatting.md` |
| `crates/tangle-rules/src/`, `crates/tangle-core/src/npm.rs` | `rules/import-graph.md`, `rules/import-bans.md`, `rules/unused-code.md` |
| `conventions.rs`, `frameworks.rs`, `commands.rs` in `crates/tangle-core/src/`; `outside.rs`, `tool_config.rs`, `lookup.rs` in `crates/tangle-lang-typescript/src/` | `rules/unused-code.md` |
| `crates/tangle-core/src/complexity.rs` | `rules/import-graph.md` (hotspots) |
| `crates/tangle-shape/src/` | `rules/file-shape.md` |
| `crates/tangle-a11y/src/` | `rules/react-native-a11y.md` |
| `crates/tangle-declare/src/`, `crates/tangle-select/src/` | `rules/declarative-checks.md` |
| `crates/tangle-external/src/`: `detect.rs`, `ruff.rs`, `ty.rs`, `biome.rs`, `oxlint.rs`, `oxlint/`, `tsconfig.rs`, `rust.rs`, `tools.rs`, `install.rs`, `owned.rs`; `catalog/` | `linters/native.md` |
| `crates/tangle-external/src/lib.rs` | `linters/native.md`, `linters/outside.md`, `how-a-run-executes.md` |
| `crates/tangle-external/src/`: `outside.rs`, `kustomize.rs`, `squawk.rs`, `catalog.rs`; `catalog/` | `linters/outside.md` |
| `crates/tangle-external/src/sync.rs`, `owned.rs` | `editors.md` |
| `crates/tangle-external/src/directives.rs`, `crates/tangle-core/src/exempt.rs` | `exemptions.md` |
| `crates/tangle-core/src/baseline.rs` | `baselines.md` |
| `crates/tangle-core/src/config.rs` | `configuration.md` |
| `crates/tangle-core/src/project.rs`, `analyze.rs` | `how-a-run-executes.md` |
| `crates/tangle-lang-*/src/` | `languages.md` |
| `qlty/` | `qlty.md` |
| `packaging/`, `scripts/package.py`, `scripts/publish-npm.sh`, `scripts/release-assets.sh` | `install.md` |

A file missing from this map still counts: find its pages by searching.


```sh
grep -rn '<flag, key, rule id or old default>' docs/src README.md
```

Also check:

- a new, renamed or removed rule or tool: `rules/overview.md` and `introduction.md`;
- a new or removed config key: `configuration.md`;
- the order of steps, or what a run reads, executes or contacts: `how-a-run-executes.md`;
- a change that makes a repository do something to upgrade: a section in `upgrading.md` and the
  matching "Upgrading to" section in the README.

## 3. Edit the docs

- **Check each sentence against the code**, not against the README or the old page. Where it
  describes run behaviour, run the binary (`cargo run --quiet --bin tangle -- …`) on a small
  scratch case outside the repository.
- **Distrust "every", "only", "never" and "all".** Look for the exception first. State what was
  verified, and scope the sentence to it.
- Remove statements the change made false, as well as adding new ones.
- Write rule ids, tool names and check kinds in backticks: the guard checks look for them there.
- Write `<version>` for a release number. Nothing updates a literal one in `docs/src`.
- Never write an HTML comment that opens with a `tangle: allow` directive in Markdown: it is live.
- A new page needs an entry in `docs/src/SUMMARY.md`.
- Before renaming or removing a heading, search for links to its anchor
  (`grep -rn '#old-heading' docs/src README.md crates`). No check catches a broken anchor.

## 4. Verify

```sh
cargo run --quiet --locked --bin tangle -- check . --only declarative
mdbook build docs
```

- The first fails when a rule id or tool name is mentioned nowhere in `docs/src`, when a check
  kind is missing from `rules/declarative-checks.md`, or when `SUMMARY.md` and the pages differ. It proves a name is mentioned, not that the text about
  it is right: step 3 is what does that.
- Use the mdBook version `.github/workflows/docs.yml` pins. If `mdbook` is not installed, say the
  build was not run locally; the pull request builds it.
- Never make a guard check pass by weakening it, or by adding a name without describing it.

## 5. Report

One or two lines: the pages changed and why, or "no user-visible change". Name any statement you
could not verify.
