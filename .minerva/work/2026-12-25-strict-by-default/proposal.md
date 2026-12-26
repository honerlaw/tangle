# Proposal: strict-by-default

**Date**: 2026-12-25
**Status**: Shipped (2026-12-25)

## Goal
In 5.0 a repository with no `tangle.toml` gets every built-in rule that needs no repository fact,
at strict defaults, and ESLint wherever it already has a flat ESLint config. Turning a built-in rule
off, or below error, takes a reason that cites a record, as switching off a linter does.

## Why
Since 4.0 fifteen linters run from what they find, but eight of tangle's own rules
(`cognitive-complexity`, `one-export`, `file-length`, `copied-code`, `unused-file`,
`unused-export`, `unused-dependency`, `undeclared-dependency`) and ESLint stay off until a section
exists, and nothing says so. The user asked for everything to default to "extremely strict", saw
the table of defaults below, and asked for it to be built and shipped as 5.0.
`severity = "off"` also switches a rule off with no reason given, which no linter allows. (Thresholds,
`paths`, `exclude` and `entries` stay plain options: they are visible scope, not in this unit.)

Measured on 4.0.0 with every rule forced on and no `entries` (scratch copies):
| Repo | Findings | Mostly |
|---|---|---|
| seekless (31,620 files) | 1,920 | 813 unused-file, 473 file-length, 326 unused-export, 135 one-export |
| tryanllm | 155 | 148 unused-file: ALL are Expo Router routes, config files and what they import |
| lorestrom | 412 | 380 unused-file: same cause |
So the shape rules are ready to default on; the unused rules first need to know what runs a file
from outside the import graph.

## Approach
**A. Defaults, per key.** A key a section does not write keeps its default; a written key replaces
its default. `severity` and `reason` say nothing about the other keys. So `[rules.one-export]
max = 2` still skips `index.*`, and `exclude = ["x"]` stops skipping it.
| Rule | Defaults |
|---|---|
| cognitive-complexity | `max` 15, every TS/JS/Python/Rust file (unchanged, now on) |
| file-length | `limits`: 200 with `count = "code"`, every TS/JS/Python/Rust file but declaration files. Written `limits` replace it whole; `limits = []` is an error |
| one-export | `max` 1, `exclude` `["**/index.*"]`. Always skipped, whatever is written: tests, `__init__.py`, declaration files (as today), tool configs, the files the JavaScript frameworks of B name (Next's `route.ts` must export GET and POST), `noxfile.py`, and Alembic's `env.py` and versions (`upgrade` and `downgrade`). Django's modules are judged |
| copied-code | `min-tokens` 100, `exclude` the `tests` globs. A section that relied on tests being scanned writes `exclude = []` (upgrade notes) |
| unused-file, unused-export, unused-dependency, undeclared-dependency | on |
All eight skip `.minerva/` (that fixed name, not the configurable `records`, which would be an off-switch): work records keep the
scripts a unit ran, never maintained after. A file there is not reported, is not an entry, and what
it imports counts as no use of a file, export or dependency. Other dot-directories are judged by the shape rules.
The error "matches no file it checks" is raised only when a written `paths` entry selects nothing, or
a written `exclude` empties a set the default skips had left non-empty. So `exclude = ["**"]` over
real files is still an error, and a repository whose only source is `src/index.ts`, a tool config, or
tests is clean, as is one with no source at all.

**B. What runs a file from outside the graph.** `tangle-core/src/conventions.rs` classifies paths
from the file list and the manifests; the language plugins, which own resolution, turn what other
files name into entries. This amends the decision
`2026-12-13-decision-unused-code-follows-knips-model...` ("never a tool-specific plugin", "each new
exception needs its own replan"): the user asked for these rules by default and was told tangle has to
learn the common frameworks. Still true: manifests and sources only, never `node_modules`, the same
answer installed or not. Promote writes the amending entry.
- Path conventions: tool configs `*.config.{ts,mts,cts,js,mjs,cjs}` beside a package.json or at the
  root (so `src/feature.config.ts` stays ordinary source), `.*rc.{js,cjs,mjs,ts}`; files with a `#!` line; files under a dot-directory; files under a
  package's or the root's `scripts/` or `bin/`. Known price, recorded with the
  amending entry: dead code there is not seen; nor is an undeclared `.rs` helper under `tests/`, or a file a
  Makefile, workflow, script or Dockerfile only mentions, or a tool config lists only to ignore; nor an unused `main`, `cli` or `index` or what an `index` re-exports.
- A package's conventional entry, as in knip: `index`, `main` or `cli` in a package directory (or the root)
  or its `src/`, in TypeScript or JavaScript.
- Frameworks, for the files whose nearest package.json (or an ancestor's) declares them: Next.js,
  Expo Router, Remix / React Router, SvelteKit, Nuxt, Astro, Gatsby, TanStack Router, Docusaurus,
  Remotion, Storybook.
- Python: `setup.py`, `noxfile.py`, `sitecustomize.py`, Alembic's `env.py` and versions, Django's
  conventional modules when a `manage.py` exists.
- Rust: a `.rs` file under the `tests` globs, or one an `include!` names, is not an orphan.
- (As built, the rest of B is as `replan.md` amends it: which command words are Python modules, which
  config keys take globs, stylesheets, React Router's `routes.ts`, and what credits a dependency.)
- Files other files name: `new URL('./x', import.meta.url)` in any module (a worker loaded by URL); a
  path in a tool config's string literals (`entry`, `setupFiles`, `schema`), in
  `wrangler.{toml,json,jsonc}` `main`, or in a Dockerfile, compose file, Procfile, Makefile, shell
  script or workflow. It is tried from that file's directory, then the root, then the package
  directories, where it counts only if exactly one has it; the first hit wins, with
  build output mapped to source as for `package.json`; and Python's `module:app` and `-m module`.
  Commands there still do not credit a dependency (as the 2026-12-13 decision has it).
- Importers tangle does not parse: `.html` `<script src>` (root-absolute paths from the HTML file's
  directory and its `public` sibling's), `.vue`, `.svelte`, `.astro`, `.mdx`. The TypeScript session
  gets a method that resolves a specifier from a path; targets are entries, and packages go to a new
  serde-skipped `Graph` field that `unused-dependency` reads (graph JSON unchanged).
- A dependency a tool config names as a string literal counts as used.
`entries` still adds to these.

**C. ESLint is detected** from flat configs (`eslint.config.{js,mjs,cjs,ts,mts,cts}`) when a
package.json at or above declares `eslint`: one root per config directory, each leaving out the
nested roots, and none planned for a root with no JS/TS file of its own. An `[external.eslint]` section
always runs, where it does today: at its `roots`, else at `"."`. Detection applies only without one. Legacy `.eslintrc*` is not
detected (ESLint 9 dropped it, and tangle already passes flat-only flags): documented. Outcomes:
- not installed: a run error naming the install command, as for detected tsc;
- detected and it cannot lint (exit 2, a config that does not load, nothing linted): one
  `eslint/not-evaluated` finding on the config file, and the run goes on, as decided for detected
  outside linters. With an `[external.eslint]` section it stays a run error.
Detecting ESLint also holds its `eslint-disable` comments to the citation rule, as for every tool
that runs (upgrade notes).
Warnings are findings by default, for section roots too (`warnings = false` still accepted per root;
upgrade notes). The rules stay the repository's.

**D. Cited switch**: `[rules.<id>] severity = "off" | "warning" | "note"` needs
`reason = "... (.minerva/...)"`. Uncited: a `suppression-uncited` finding, and the rule runs at
error. The finding is a meta finding, computed from the config and reported under every `--only`, as an
uncited tool switch is. `reason` without a lowered severity is a config error. Thresholds, `paths` and `exclude`
stay plain options.

**E. Unchanged**: kubeconform and squawk still ask for their fact (`external-coverage`). `layers`,
`banned-edges`, `independence` need declarations and stay silent without them.
`unresolved-import` stays behind `--strict` (depends on an install).

**F. Surfaces.** `RuleConfig` gains a `reason` field; the `opted_in` gate (tangle-shape) and its twin in
unused.rs go; module docs that say "off until configured"; `scripts/qlty-smoke.sh`, whose sample now
has more than three findings; CLI tests that assume the rules are off; docs pages configuration, rules overview (its
"off until configured" table), severity,
file-shape, unused-code, native linters, exemptions; README, docs/src (with "Upgrading to 5.0"), tangle's own config and baseline. Under Qlty
(`--only graph,unused,shape,declarative`) the rules now run too. The upgrade notes say this, and that
`.rs` files under `tests/` no longer count as orphans; and that newly skipped files leave
stale baseline entries and unused exemptions behind: run `tangle baseline --lower`, delete the exemptions it
names, then `tangle baseline` for the new findings.
Released by `feat!:` through semantic-release.

## Alternatives considered
1. **(picked) change the defaults in the rules, with conventions in core.**
2. `tangle init` writes a strict tangle.toml. Rejected: a repo that never runs it, or predates a
   new rule, silently lacks it, and every repo carries boilerplate.
3. `strict = true` / a preset key. Rejected: opt-in again; the user asked for the default.
4. Phases, or stacked PRs on an integration branch. Phases: every merge to main releases, so several
   majors and re-baselines. A branch: one release too, but it runs outside the CI and release flow for
   changes that depend on each other anyway. One PR.

## Success criteria
1. With no tangle.toml, a fixture violating each of the eight rules gets a finding of each; one with
   no source files, only a tool config, only `index.ts`, or only tests is clean; `exclude = ["**"]` over real files is still an error; per-key defaults
   are tested for one-export, copied-code and file-length.
2. Two-sided tests (convention file and its imports not reported, an unrelated dead file beside it
   still reported) for every bullet of B, each named framework included, and for both ways a
   dependency is credited. Negative: a path two packages both have, named without either, is no entry; nor is a
   Python module named only by a YAML key, an image or another command's `-m`.
3. A Next `route.ts` exporting GET and POST is not a one-export finding; an ordinary file with two
   exported functions is.
4. Off / warning / note without a cited reason: `suppression-uncited`, and the rule still fails the
   run. With one: honoured. `reason` alone: config error. Also under `--only` another rule.
5. ESLint runs with no section when a config and a declared dependency exist, not when either is
   missing; a section without `roots` still runs at `"."`; nested
   roots are linted once; a warning is a finding; each outcome in C is tested.
6. On scratch copies with no `entries`: tryanllm unused-file findings from 148 to at most 5,
   lorestrom from 380 to at most 40 outside `tooling/lint-fixtures`; seekless, from 813, has none left
   under a Workers container, an Expo route or a dot-directory. Every tryanllm and lorestrom finding left, and a
   sample of 40 of seekless's, is looked at: none is a framework, tool-config or deploy false alarm, or it
   is named in the docs as a case for `entries`. Existing sections still load, bar an uncited lowered severity.
7. README and docs describe the defaults and the upgrade; `tangle check .` on tangle exits 0; the
   full suite passes.

## Open Questions
None.
