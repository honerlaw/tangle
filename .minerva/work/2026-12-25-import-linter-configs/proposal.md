# Proposal: import-linter-configs

**Date**: 2026-12-25
**Status**: Shipped (2026-12-26)

## Goal
`tangle import` reads the linter and formatter configs a repository already has, writes every setting
tangle accepts into `tangle.toml`, and says what happened to each setting it did not write. After it, a
team deletes the old configs, runs `tangle sync` for editors, may git-ignore the synced files, and
maintains one config.

## Why
Moving to tangle today means reading each config by hand: `external-config` says "move its settings into
[external.ruff] or cited [[exemptions]]" and leaves the work to the reader. The user asked for an import
command so settings go in once and sync back out, with the tools' own files git-ignored.
tangle owns rule selection, levels and thresholds, and the repository owns facts (`owned.rs`, and 5.0's
strict-by-default). So import cannot be a copy: it sorts settings, never loosens the policy, and never
drops one silently. Rejected: accepting levels and thresholds as pass-through (undoes that policy);
driving the tools' own migrators (two sources only, some need Node, and lose which keys were written).

## Approach
**Command.** `tangle import [PATH] [--config FILE] [--reason TEXT] [--dry-run]`. Reads the files git shows
(`Project::files`), skipping one whose first line is `tangle sync`'s marker. Edits tangle.toml with
toml_edit, keeping comments and order; creates it if absent. `--dry-run` prints the entries it would write
and the report, and writes nothing. It never deletes or edits another file.

**Every setting read ends as exactly one row:**
| Outcome | When |
|---|---|
| imported | a fact on tangle's allowlist: written to `[external.<tool>]` |
| exempted | a rule turned off for some paths, and `--reason` given: a cited `[[exemptions]]` |
| needs a reason | the same without `--reason`: the entry it would write is shown |
| already so | tangle does it anyway: a rule selected; `target-version` equal to requires-python; the value already in tangle.toml; turning off a rule tangle leaves off (Ruff's and Biome's EXCLUDED, `useLiteralKeys` when tsc runs, a Biome domain the repository does not use) |
| kept | tangle.toml, or a config read earlier, has another value: that one stands, both are shown |
| not carried | tangle has no place for it: why, and what to do instead |

"Not carried" covers levels, thresholds, tool-wide excludes, unstable options, a rule turned off
**everywhere** (fix it or `tangle baseline`; the precedent in the 2026-12-14 strict-linter adoption record),
a Ruff selector that is a prefix (`D`, `ALL`), and a rule name the pinned Biome does not know (named, no
rename list: the user's decision). "Everywhere" is everywhere its config reaches: a nested config's own rule-off,
and a pattern that is only `**` or `**/*`, count as it. Per-path switches of a whole tool part: a Biome override's
`formatter.enabled: false` and Ruff's `[format] exclude` are rule-offs of `biome/format` and `ruff/format`; an
override's `linter` or `assist` off, and a group-level setting, are not carried, as an exemption names one check.
A Biome rule's exemption takes its group from the pinned catalog, not from the config. `--reason` must pass `tangle_core::reason::problem`, else exit 2 and
nothing is written; it applies to every per-path rule-off of that run.

**What is read.**
| Source | Goes to |
|---|---|
| `.ruff.toml`, `ruff.toml`, `[tool.ruff]` (lint settings at top level too; renamed rule codes by their new name) | `external.ruff`, exemptions |
| `[tool.black]`, `[tool.isort]` | `external.ruff` format / isort |
| `biome.json(c)` (Biome 2; from 1.x its renamed format keys and overrides' `include`) | `external.biome`, exemptions |
| `prettier` in package.json, `.prettierrc` (JSON, YAML), `.prettierrc.{json,yaml,yml,toml}` | `external.biome.format` |
| `.editorconfig` at the root, under Prettier or a Biome config with `useEditorconfig` | `external.biome.format` |
| `ty.toml`, `[tool.ty]` | exemptions |
| `rustfmt.toml`, `clippy.toml` and dotted forms | `external.rustfmt.style`, `external.clippy.rule-options` |
| `actionlint.yaml`/`.yml` in `.github`, `.squawk.toml` | `runner-labels`; `assume-in-transaction`, `pg-version` |

- One live config per tool and directory, in the tool's own order; a shadowed one is a single "not read" row.
- Named with one line, not read: `.prettierignore`, Prettier program configs, `.flake8`, `.isort.cfg`, pylint,
  those sections of setup.cfg and tox.ini, and configs of the other outside linters. ESLint's config and
  tsconfigs are reported as staying: tangle reads them where they are, so they stay committed.
- `.editorconfig` gives only `indent_style`, `indent_size`/`tab_width`, `max_line_length`, `end_of_line` (and, for Prettier, `quote_type`) from
  `[*]` and sections naming JS/TS files. Only those get rows, and it is never listed as replaced.
- Prettier's defaults are written where they differ from Biome's: spaces, and `trailingComma` `es5` when the
  repository's Prettier is version 2. `.editorconfig` sits between them and Prettier's own keys.
- What an `.editorconfig` means is worked out per script, as the script's own formatter reads it (Prettier 1, 2 or
  3, or Biome, with nested files merged in), and the most common style is the one imported (`vote.rs`). A setting
  is judged by what it comes to, not by its name. Nested files are named, never imported.
- A value the formatter tangle runs cannot take, or fails on (an indent width of 0), is not carried (`limits.rs`).

**Inheritance (the user's decision).** A Biome `extends` or Ruff `extend` naming a file in the repository gives
its format and facts, resolved into the child first: a key the child writes replaces the base's, and a later
base in a list beats an earlier one. The base's rule-offs are listed "not carried", never exempted. `"//"` is
the root config, read already. A file that is a base and also governs files is both (replan.md). A package, URL or missing base is a "not carried" row, and the "replaced" list
warns beside that config.

**Precedence.** tangle.toml, then configs from the root down (path order within a depth), and per directory the
tool's own config before Black, isort and Prettier. A biome.json whose formatter is disabled gives no format
facts. Scalars: first wins. Lists of facts: union across directories. tangle has one style per repository, so a
nested config's row says it now applies everywhere. That holds for a config with no scripts beneath it too: where a
config sits does not say who uses it (`prettier --config`).

**Exemptions are never wider than their source.** tangle's `*` crosses `/`.
- Ruff patterns with a slash cross too (measured, 0.17.7): carried as written. A slash-less one matches a
  basename, so it is judged as `**/X`.
- That, Biome's and ty's patterns are carried only when every segment is a literal or a whole `**`, or the last
  is `*<literal suffix>` directly after `**` (`**/*.ts`). Not `test_*.py`, `*.test.*`, `src/*.ts`. Braces expand
  first and all must pass. Negations (Ruff's `!` patterns too) and Biome and ty patterns that name a bare
  directory are not carried; nor is a Ruff `[format] exclude` entry that is not a file pattern (it matches
  directories as well: only an entry whose last segment ends in `.py` or `.pyi` is).
- **An override that subtracts files carries nothing**: ty `exclude`, a Biome `!` entry, a Biome 1.x `ignore`.
  Every rule-off in it is "not carried", its positive patterns included.
- A pattern `tangle sync` could not write back for that tool (`owned::segment_globs` gives none) is not carried.
- A nested config's patterns get its directory's prefix.
- Not carried when the pattern matches a workspace file governed by a nested config of the same tool, which the
  outer config did not reach; nor when a later Biome or ty override sets the same rule to anything else.

**Only valid output.** A section is written only for a tool with something to lint. The edited document is parsed
and passed through `tangle_external::from_config` before the write; a failure is exit 2 and nothing written.
squawk's section is written only with `assume_in_transaction`, which it requires.

**Report.** On stdout, grouped by source file, then next steps: files `tangle sync` replaces and tables to
remove; files tangle does not need but writes no substitute for (Prettier, Black, isort, actionlint, squawk),
to delete only if nothing else reads them; settle "not carried" rows before `tangle sync`, which overwrites
those files; delete exemptions `tangle check` calls `suppression-unused`; `tangle baseline`; and for git-ignoring
the synced files, the .gitignore lines, `git rm --cached`, and no `tangle sync --check` in CI.
Exit 0 when it ran, whatever was not carried.

**Git-ignored synced configs** already work: `tangle check` reads none, a missing one is no finding, a stale one
is `external-config` drift naming `tangle sync`. A test pins it; the docs stop saying they must be committed.

**Shape.** `tangle-external/src/import/`: a module per source family returning settings, and one merging them,
unit-tested; `tangle-cli/src/import.rs` edits the document and prints. Allowlists in ruff.rs, biome.rs and rust.rs
are reused, never copied. New direct dependencies: `json-strip-comments` and `ignore` (for
`.prettierignore`), both already in the lockfile.

## Success criteria
1. On a fixture with Ruff, Biome, rustfmt and clippy configs, `tangle import` writes the facts; deleting the
   originals and running `tangle sync` gives configs with the same values for them.
2. Every leaf key in every fixture config (other than `.editorconfig`) appears in exactly one row, a list of rules
   counting once per rule: a test counts keys in and rows out.
3. Without `--reason` no exemption is written and each is listed. With a citing one they are written and
   `tangle check` reports no `suppression-uncited`. With a non-citing one nothing is written and the exit is 2.
   No exemption is written for a rule tangle leaves off or a rule off everywhere.
4. A second run changes nothing. Comments, order and values in an existing tangle.toml survive.
5. `--dry-run` writes nothing.
6. Files formatted the way Prettier does under a fixture's options pass the imported Biome format check, for the
   options and values `[external.biome.format]` takes; a row says of each other one that it is not carried.
7. A table test compares every carried Ruff, Biome and ty shape with that tool's own matching over sample paths,
   including directories named like files (`a/test_dir/foo.py`, `x.test.d/y.ts`): none is wider. Overrides that
   subtract files (all three forms) and Ruff's `!` patterns give no exemption, and every exemption written survives `tangle sync`.
8. Within a config's chain a base, whatever its name, gives its style with the child's values winning, and none of
   the rule-offs of a file that is only a base is exempted. A base that is also live competes under Precedence.
9. Git-ignored synced files: missing gives no `external-config` finding; stale gives one naming `tangle sync`.
10. Docs (cli, editors, native linters, upgrading, README) describe it; full suite, `tangle check .` and CI pass.

## Open Questions
- None blocking. Deleting the replaced files stays out: it is destructive, and `external-config` already holds a
  team to it.
