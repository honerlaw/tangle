# What runs a file is read from conventions and from the files that name it

**Date**: 2026-12-25
**Type**: decision
**Theme**: unused-code
**Summary**: Unused-code entries include framework, tool-config and script conventions plus files a Dockerfile, workflow, config or HTML/Vue file names; amends "never a tool-specific plugin"
**Context**: .minerva/work/2026-12-25-strict-by-default (see git history if the worktree has been cleaned up)

## Context
With the unused rules on and no `entries`, three real repositories reported 813, 148 and 380 unused
files; nearly all were routes, tool configs, workers and scripts. Knip answers this with a plugin
per tool. The 2026-12-13 decision ruled plugins out, which was right while the rules were opt-in and
`entries` was the first thing a repository wrote.

## Finding
- **A static table, not plugins.** `core/frameworks.rs` maps a declared dependency to globs;
  `core/conventions.rs` adds tool configs, dot-directories, `scripts/`, `bin/`, package `index`/`main`/`cli`,
  Django and Alembic. Only project files are read, so the answer is still the same installed or not.
- **Files that name a file** are read as text: tool-config strings, wrangler `main`, command files
  (`core/commands.rs`), and the imports of `.html .vue .svelte .astro .mdx`, resolved by the language
  session. A path is tried from the naming file, then the root, then the one package that has it.
- **Result:** 129, 0 and 78 (every one of the 78 in a lint-fixture directory). A sample of 40 of the
  129 held no framework, config or deploy false alarm.
- **The price is hidden dead code:** a config, script, route or `index` nobody uses is not reported, nor
  is what it alone imports.

## Implications
- Err toward a syntactic shape, never "any word that matches a file". Splitting command words at `:`
  first made every YAML key a Python module, so a dead `jobs.py` or `db.py` went unreported in any
  repository with a workflow; a translation extractor's `input: ['src/**']` is a scan list, not
  entries. A false entry is silent; a false finding is not.
- A glob counts only under a key that means entries (`entry`, `schema`; `input` for bundlers). Left to
  `entries`: paths built at run time, `import.meta.glob`, scripts run by hand from `src/scripts/`.
- Commands outside `package.json` still credit no npm dependency, so tangle's own release tooling
  exemption stands.
- Expect to add rows as frameworks appear; each needs a used file and an unused one beside it as tests.

## Related
- [[2026-12-13-decision-unused-code-follows-knips-model-from-the-graph-manifests-and-lockfile]] — amends: conventions and named files are now entries; its export and dependency model stands
- [[2026-12-25-decision-every-rule-runs-at-a-strict-default]] — the change that needed this
