# Formatting

`tangle format` writes what `tangle check` reports as formatting findings (`biome/format`,
`ruff/format`, `rustfmt/format`). It runs Biome, `ruff format` and rustfmt under the configs
`tangle check` runs, so `[external.<tool>.format]` and `[external.rustfmt.style]` decide the
style.

```sh
tangle format                   # every file check judges
tangle format src/app.ts lib/   # only these files, and the files under lib/
```

## Which files

Exactly the ones `tangle check` judges for formatting:

- the workspace's JavaScript and TypeScript files for Biome, and Python files for Ruff, when
  the tool is enabled (detected or configured);
- the Rust files `cargo fmt --all --check` reports under each rustfmt root.

The workspace is `tangle check`'s: the files git tracks or would add, less a tracked file
deleted from the working tree and tangle's `exclude`.

Left alone:

- Markdown, JSON, YAML and everything else no tool formats in `tangle check`;
- a file a cited exemption of `<tool>/format` covers: an `[[exemptions]]` glob, or an inline
  `tangle: allow` or `allow-file` naming it anywhere in the file.

## Paths

- `tangle format a.ts lib/` formats only those files and the files under `lib/`, relative to
  the current directory.
- `--path` names the project root (default `.`).
- A named file no tool formats is left alone with a note.
- A path that does not exist is an error.

## What is not written

Lint fixes, Biome's import sorting (`assist/source/organizeImports`) and Ruff's `I001` are not
formatting. `tangle check` can still report them afterwards.

## Details

- **Fetching.** Only a tool with a file to format is fetched: formatting Python files never
  fetches Biome. rustfmt runs from the repository's toolchain, as in `tangle check`.
- **Rust.** Each file goes through rustfmt on its own, with the edition `cargo metadata` gives
  its target, so naming `src/main.rs` never formats the modules it declares.
- **Baselines.** Baselined formatting findings are formatted too. Run
  `tangle baseline --lower` afterwards to drop their entries.

## Output

One `formatted <file>` line per file whose bytes changed, and a total.

| Exit | Meaning |
|---|---|
| `0` | Every tool ran |
| `2` | A tool failed (a file it cannot parse) or could not run. The other tools still ran |
