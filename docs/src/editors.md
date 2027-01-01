# Editors

tangle writes the configs of the linters it owns, so an editor extension that reads a
repository's `ruff.toml` or `biome.jsonc` would otherwise see nothing. `tangle sync` writes
those files into the repository, so an editor shows what those linters report in `tangle check`.
tangle's own rules (the import graph, file shape, unused code and
[React Native accessibility](rules/react-native-a11y.md)) have no editor config and run in
`tangle check` only.

```sh
tangle sync            # write the synced configs
tangle sync --check    # write nothing; exit 1 when one is missing or differs
```

## What it writes

`ruff.toml`, `ty.toml` (one per ty root), `biome.jsonc`, `.oxlintrc.json`, `clippy.toml` and `rustfmt.toml`, at
their roots, each marked generated.

`ruff.toml`, `ty.toml`, `biome.jsonc` and `.oxlintrc.json` each hold:

- the same rules `tangle check` runs;
- tangle's `exclude`, as the tool's excludes;
- each cited exemption, as the tool's own per-path suppression.

An exemption whose glob the tool cannot express is left out and reported.

`biome.jsonc` also turns `noDefaultExport` off in the files a framework or tool loads, as
`tangle check` does ([What a framework requires](linters/native.md#what-a-framework-requires)).
One thing it cannot carry: in an Expo package, `tangle check` accepts a `process.env.EXPO_PUBLIC_*`
read that Biome in an editor still marks with `noProcessEnv` and `noProcessGlobal`.

`clippy.toml` and `rustfmt.toml` hold only the options from `[external.clippy.rule-options]`
and `[external.rustfmt.style]`. See [Rust](#rust) below for what that leaves out.

Commit the synced files, or git-ignore them and have each clone run `tangle sync`
([Importing linter configs](importing.md#keeping-the-tools-configs-out-of-git)).

To bring settings the other way, from configs the repository already has into `tangle.toml`, run
[`tangle import`](importing.md) first: `tangle sync` overwrites a file at a path it writes.

## Keeping them in step

- `external-config` reports a synced file that has drifted, or a config file `tangle sync` did
  not write.
- `tangle sync --check` also catches one that is missing, so leave it out of CI if they are
  git-ignored.

## Pointing the editor at the same binary

Point the editor extension at the copy of the tool in tangle's cache, so the editor runs the
version tangle pins. `tangle tools list` prints the cache directory and each tool's pinned
version.

## oxlint

An editor needs `tsgolint` beside `oxlint`: point `OXLINT_TSGOLINT_PATH` at the copy in tangle's
cache. It can differ from `tangle check` in two ways:

- It judges under the tsconfig as written. tangle also applies the strict flags it forces on tsc, so
  set those options in the tsconfig to see the same findings (`noUncheckedIndexedAccess` and
  `exactOptionalPropertyTypes` change the most).
- It also lints files no tsconfig includes, where types are missing and findings can be false.

## Rust

Neither clippy nor rustfmt has a stable per-path config. Their `[[exemptions]]` and tangle's
`exclude` apply in `tangle check` only, like inline `tangle: allow` comments: an editor still
shows those findings.

Pass clippy the same groups in the editor. For rust-analyzer:

```json
{
  "rust-analyzer.check.command": "clippy",
  "rust-analyzer.check.extraArgs": ["--", "-W", "clippy::all", "-W", "clippy::pedantic"]
}
```

## Formatting on save

An editor that formats with the synced `biome.jsonc`, `ruff.toml` or `rustfmt.toml` writes the
same style [`tangle format`](linters/formatting.md) writes.
