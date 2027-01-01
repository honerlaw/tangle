# Qlty plugin

tangle reports SARIF, so it runs standalone or as a [Qlty](https://qlty.sh) plugin. The tangle
repository is a Qlty plugin source.

## Setup

Add to `.qlty/qlty.toml`, with a release number in place of `<version>`:

```toml
[[source]]
name = "tangle"
repository = "https://github.com/honerlaw/tangle"
tag = "v<version>"

[[plugin]]
name = "tangle"
version = "<version>"
```

The README's [Qlty plugin section](https://github.com/honerlaw/tangle#qlty-plugin) carries the
same snippet with the latest release filled in.

Qlty downloads the binary from the repository's GitHub releases (`tangle-<target>.tar.gz`).

## What the plugin runs

```sh
tangle check . --only graph,unused,shape,a11y,declarative --format sarif
```

- It runs once over the whole repository: a literal `.` target, no batching and no result
  caching. A cycle can change because of a file other than the one you edited.
- It runs tangle's own rules only. Qlty runs the language and outside linters through its own
  plugins, so detection and `[external]` sections do not run them a second time.
- A committed `tangle-baseline.json` is honoured by the plugin too.

## Diff mode caveat

Plain `qlty check` (changed files only) drops findings whose primary location is not a changed
file.

- A cycle is reported at one import site, so a cycle created by editing a *different* file of
  the cycle is hidden in diff mode.
- The same applies to coupling and hotspot findings, reported at line 1 of the module they
  describe, when a different file's edit pushes them over a threshold.

Gate CI on `qlty check --all`, or on `tangle check` itself.
