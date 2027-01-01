# Importing linter configs

`tangle import` moves the settings of the linters and formatters a repository already has into
`tangle.toml`, so there is one config to maintain. [`tangle sync`](editors.md) then writes the
configs editors read back out of it.

```sh
tangle import --dry-run    # print what would be written, and write nothing
tangle import              # write it
tangle import --reason "tests may assert freely (.minerva/knowledge/x.md)"
```

It writes `tangle.toml` and nothing else. Comments, order and values already there are kept, and
running it again changes nothing. It needs no network.

## Moving a repository

1. Run `tangle import --dry-run` and read the report.
2. Run `tangle import`, with `--reason` if some rules are off for some paths on purpose.
3. Settle what the report calls "not carried" while the old configs are still there.
4. Delete the old configs, and run `tangle sync` if your editors read them.
5. Run `tangle check`. Fix what it finds, or accept it for now with `tangle baseline`.

## What it reads

| Config | Goes to |
|---|---|
| `ruff.toml`, `.ruff.toml`, `[tool.ruff]` | `[external.ruff]`, exemptions |
| `[tool.black]`, `[tool.isort]` | `[external.ruff]`: Ruff formats and sorts imports in their place |
| `biome.json`, `biome.jsonc` | `[external.biome]`, exemptions |
| `.prettierrc` (JSON, YAML or TOML), `prettier` in `package.json` or `package.yaml` | `[external.biome]`: Biome formats JavaScript and TypeScript in its place |
| The root `.editorconfig` | `[external.biome]`, when Prettier is in use, or a Biome config sets `useEditorconfig` |
| `ty.toml`, `[tool.ty]` | exemptions |
| `rustfmt.toml`, `clippy.toml`, and their dotted names | `[external.rustfmt.style]`, `[external.clippy.rule-options]` |
| `.github/actionlint.yaml`, `.squawk.toml` | `runner-labels`; `assume-in-transaction` and `pg-version` |

Prettier's own defaults are written too where Biome's differ (spaces rather than tabs, and what
versions 1 and 2 do with trailing commas and arrow functions). Neither they nor `.editorconfig` are
where a Biome config already formats the directory Prettier is set up in, or where Prettier's config
is one tangle does not read, as that may say otherwise. Where Prettier is a dependency at the root
and most scripts are under a config further down (`web/.prettierrc`), the defaults fill in only what
that config leaves out. The version is the newest your manifest
allows, by way of a pnpm, Yarn or Bun `catalog:` too, and the newest there is when it names none.

An `.editorconfig` can say different things for different files, and tangle has one style. The import
takes the style most of your scripts have, not counting those the formatter is told to pass over, and lists what
the other sections say as not carried. Only the one at the root is imported, with what nested
ones change for most scripts left out; the report names those files, for you to write their style.
A line Prettier 3 or Biome cannot parse, such as a comment after a section's name, makes them ignore
the whole file, and the import does the same. Biome matches a few patterns with an empty choice
(`*.[jt]s{,x}`) to fewer files than Prettier; the import goes by Prettier's reading.

`endOfLine: "auto"` keeps each file's own line endings, which Biome cannot do, so it is not carried. Nor are
options tangle has no setting for, such as `singleAttributePerLine`: files that rely on one are
formatted anew.

ESLint's config and the `tsconfig.json` files stay where they are, and stay committed: tangle
reads them in place.

Prettier configs that are programs, flake8's, pylint's and the other outside linters' configs are
named in the report and not read.

## What becomes of each setting

tangle owns which rules run, at which level and threshold, and the repository owns facts
([Native linters](linters/native.md#the-repository-owns-facts-not-policy)). So an import is not a
copy, and the report gives every setting one of these:

| Outcome | Meaning |
|---|---|
| imported | A fact tangle takes, such as the line length: written to `[external.<tool>]` |
| exempted | A rule off for some paths, written as an [`[[exemptions]]`](exemptions.md) entry citing `--reason` |
| needs a reason | The same, without `--reason`: the entry it would write |
| already so | tangle does it anyway, or `tangle.toml` says it |
| kept | `tangle.toml`, or a config read earlier, says something else, and that stands |
| not carried | tangle has no place for it: why, and what to do instead |

Not carried are levels, thresholds, one tool's excludes, groups of rules (`D`, `suspicious`), and a
rule turned off everywhere, by one pattern or several: fix its findings, or accept them with
`tangle baseline`. Nor is a value the formatter tangle runs would refuse, such as a `printWidth` above
Biome's 320. A `select` is not turned into
[`only`](linters/native.md#ruff-a-group-at-a-time); where `tangle.toml` already has one, the
report says which entries it leaves off entirely, and they get no exemption. Biome's
`noDefaultExport` turned off only in files a framework or tool loads, such as `src/app/**` in an
Expo Router app, is already so and gets no exemption
([What a framework requires](linters/native.md#what-a-framework-requires)). Only the JavaScript
and TypeScript files it names count, so a stylesheet beside the routes changes nothing. Files that
only React Router's `app/routes.ts` names keep the rule, so an override over them is still exempted. A Biome rule
that has since been renamed is reported by its old name.

`--reason` must cite a record, as every exemption's does, or nothing is written. It goes on every
exemption of that run. `tangle check` reports one that exempts nothing as `suppression-unused`:
delete it.

## Several configs

- **Values in `tangle.toml` win**, then the config nearest the root, and of two as
  near, the first by path. In one directory, a tool's own
  config comes before Black's, isort's or Prettier's. Lists, such as first-party packages, are
  joined.
- **One style for the repository.** tangle has no style per directory, so a nested config's value
  applies everywhere, and its row says so. That goes for a `docs/.prettierrc` meant only for Markdown
  too: write your scripts' own style in its place in `tangle.toml`. If they have a config, its rows
  marked "kept" show what that is; an option it leaves out is Prettier's default.
- **A base config** (`extend`, `extends`) that is a file in the repository gives its style beneath
  the config that names it. The rules it turns off are listed, not exempted, unless it is itself
  the config of some files: a `ruff.toml` or `biome.json` at the root, or in a directory whose files
  use it, is imported like any other. A base from a package or a URL is not read, and the report
  says so before it tells you to delete anything.

## Exemptions are never wider

tangle's `*` also matches across `/`, and most linters' does not. An import writes an exemption only
where it covers no file the old config still checked:

- `**/*.test.ts`, `tests/**` and plain paths carry over. `src/*.ts` and `test_*.py` do not: in tangle
  they would take files in deeper directories, or under one named like the file. Ruff's patterns
  with a `/` in them do carry over, because Ruff's `*` crosses `/` too.
- An override that leaves some files out (`exclude`, `!generated/**`), or that a later one undoes,
  carries nothing.
- Nor does a pattern that reaches into a directory with a config of its own, even one that does not
  parse.

Write those by hand, with a glob that says what you mean.

## Keeping the tools' configs out of git

Once `tangle.toml` is the one config, the files `tangle sync` writes can be git-ignored:

1. Add the paths the import lists to `.gitignore`, and `git rm --cached` any that are tracked.
2. Have each clone run `tangle sync`, from a `prepare` script or a `make setup`, say. Until it does, an
   editor there has no config to read. `tangle check` needs none of them.
3. Leave `tangle sync --check` out of CI, where the files are missing.

When `tangle.toml` changes, `external-config` reports a clone's old copy until `tangle sync` runs
again.
