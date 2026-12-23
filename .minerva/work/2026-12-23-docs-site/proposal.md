# Proposal: docs-site

**Date**: 2026-12-23
**Status**: Shipped (2026-12-23)

## Goal

A public documentation site for tangle on GitHub Pages (https://honerlaw.github.io/tangle/, unless the account serves Pages from a custom domain), built from Markdown in this repository. A reader who has never opened the README can find:

- (a) everything tangle looks for: every rule, every declarative check kind, every native and outside linter, and the meta findings;
- (b) how a `tangle check` run executes, stage by stage, from file discovery to the exit code;
- (c) how to install, configure, exempt, baseline and integrate it (Qlty, editors).

## Why

- The user asked for "a documentation site that highlights everything the tool looks for, how it executes, etc.", as "a github page to make it easy".
- The README is one page of more than a thousand lines with no navigation or search, and no single place describes a run end to end: the stages are spread over Usage, Rules, Exemptions, Baselines and Native linters.
- GitHub Pages keeps the site in this repository, like the releases: no other service or account.

## Approach

### Generator and layout

- mdBook 0.5.4: `docs/book.toml`, `docs/src/SUMMARY.md` and Markdown pages under `docs/src/`. Default theme, with its sidebar, search and light/dark themes. `git-repository-url` and an edit link point at this repository.
- `docs/book.toml` sets `[build] create-missing = false`, so a `SUMMARY.md` entry naming a missing file fails the build instead of creating an empty page, and `[output.html] site-url = "/tangle/"`, so the 404 page loads its assets under the project path.
- The build output `docs/book/` is added to `.gitignore`: tangle analyzes every file git shows, so built JavaScript must never be visible to `tangle check`.
- No package manifest, lockfile, JavaScript, TypeScript or Python is added.
- Rejected:
  - Jekyll with GitHub's branch build: nothing builds before merge, and its remote theme is third-party code with no checksum.
  - A Node or Python generator (VitePress, Docusaurus, MkDocs Material): a manifest and a lockfile under tangle's own gate.
  - Hand-written HTML: a thousand lines of reference prose kept as HTML.

### Pages

| Page | Holds |
|---|---|
| Introduction | What tangle is; a map of what it looks for (graph, shape, unused, declarative, native linters, outside linters, meta), each linking to its page; the fix / exempt / baseline model |
| Install | npm, uv/pip, cargo, prebuilt platforms, with `<version>` placeholders |
| Command line | Every subcommand and flag of `check`, `baseline`, `metrics`, `graph`, `rules`, `tools`, `sync`, `format`; output formats; exit codes |
| How a run executes | See "The run page" below |
| Rules overview | One table of every rule id with default and family |
| Import-graph rules | cycles, coupling, barrel fan-out, hotspots, layers, banned edges, independence, unresolved imports |
| Import bans | The ban keys and examples |
| File shape | one-export, file-length, copied-code, cognitive-complexity |
| Unused code | entries, unused-file, unused-export, unused-dependency, undeclared-dependency |
| Declarative checks | the four kinds, selectors, floors |
| Native linters | detection, Ruff, ty, Biome, ESLint, tsc, rustfmt, clippy, strictness, allowlists, `external-config`, `external-coverage` |
| Formatting | `tangle format`: which files, paths, what is not written, output |
| Outside linters | actionlint, zizmor, shellcheck, hadolint, tflint, checkov, kustomize, kube-linter, kubeconform, squawk, osv-scanner, trufflehog; pinning and verification |
| Configuration | `tangle.toml` top-level keys and each section, linking to the page that explains it |
| Exemptions | inline and `[[exemptions]]`, the citation rule, native directives |
| Baselines | pending findings, the exact and lenient ratchets, `--lower`, ceilings |
| Languages | how Rust, TypeScript/JavaScript and Python are analyzed, with known limitations |
| Qlty plugin | setup with a `<version>` placeholder, the diff-mode caveat |
| Editors | `tangle sync` |
| Upgrading | 1.0, 2.0, 3.0, 3.1 |

### The run page

Written from `check()` and `run()` in `crates/tangle-cli/src/main.rs`, `rules()` in `crates/tangle-cli/src/plugins.rs` and the crates they call. It gives the steps in the order the code takes them:

1. **Open the project**: load `tangle.toml`, list the files git shows (or walk the tree outside git), drop `exclude`.
2. **Assemble the rules**: the built-in plugins, then the declarative checks and the external tools from the config, with language detection applied here. Some config mistakes stop the run here (an unknown tool name, a malformed `enabled` or `reason`, a malformed `[[checks]]` entry, whatever a tool's own section reader rejects at this point); this step is not a full validation: other mistakes are reported by the step that reads the value, steps 4, 5 and 6 (see `replan.md`, 2026-12-23, both entries).
3. **Apply `--only`**: unknown names are an error; the meta rules always stay selected.
4. **Validate `[rules.<id>]`** sections against the keys each rule takes.
5. **Run the rule plugins one after another**: graph rules, unused code, file shape, declarative checks, then the external tools, whose jobs run in one pool `--jobs` wide.
   - The import graph is built on demand, by the first rule that asks for it, and not at all when no selected rule needs it (`--only declarative`). Building it means: each language plugin detects and discovers its modules, facts are extracted from every file in parallel, imports are resolved, and re-exports are seen through.
   - While the external tools' jobs are planned, a catalog tool that is not yet in tangle's cache is fetched and verified against the catalog before it runs.
6. **Apply exemptions**, which adds the `suppression-uncited` and `suppression-unused` findings.
7. **Compare with the baseline**: new, worsened and stale findings, and ceilings.
8. **Render** text, SARIF or JSON, and **exit** 0, 1 or 2.

It then says what a run touches. Each statement is scoped to the part of a run it is true for and written from the README section or source file named:

- **Reading only.** tangle's own rules (graph, shape, unused, declarative) read files and run nothing from the repository. Import resolution can read a tsconfig base in an installed package, so the graph can differ before and after an install (README "Declarative checks"; `crates/tangle-lang-typescript/src/lib.rs`; see `replan.md`, third entry).
- **Repository code that runs.** Some linters run code the repository controls. The page names those observed to, and says the list is not a guarantee about the other tools (README "Native linters"; `rust.rs`):
  - ESLint, which runs from `node_modules/.bin` and loads the repository's own config and npm plugins;
  - tsc, which runs from `node_modules/.bin`;
  - clippy, which runs as `cargo clippy`, so build scripts and proc macros run, under the repository's `.cargo/config.toml`;
  - rustfmt, which runs as `cargo fmt`.

  A cargo `[alias]` named `clippy` or `fmt` replaces the tool with the repository's own command.
- **Configuration, as the README states it** (README "Native linters"). The page makes no blanket claim that only tangle's config is read. It lists:
  - the lint config files and environment variables that do not reach a run: `ruff.toml`, `.ruff.toml`, `[tool.ruff]`, `ty.toml`, `[tool.ty]`, `biome.json(c)`, `clippy.toml`, `.clippy.toml`, `rustfmt.toml`, `.rustfmt.toml`; `RUFF_*`, `TY_*`, `BIOME_*`, `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, `CLIPPY_*`;
  - what is still read: ESLint's own config; each tsconfig; Rust flags and other build configuration in `.cargo/config.toml`; Cargo's `[lints]` table, which cannot relax the clippy groups tangle passes; `pyproject.toml` for Ruff's `target-version` and `src` and ty's `python-version`; ty's virtual environment; and `Cargo.toml` for rustfmt's edition.
- **Network.** The page lists what tangle's own code and flags show reaching the network, and says the list is not a sandbox guarantee:
  - tangle fetches a catalog tool that is missing from the cache on first use, during step 5, from the upstream release, a PyPI wheel or `go install`, or with `uv` for checkov, and verifies it against the catalog; `tangle tools fetch` does it ahead of time (`crates/tangle-external/src/catalog.rs`, `ready()` and `fetch()`; README "Outside linters");
  - osv-scanner queries the OSV service with the package names and versions in the repository's lockfiles (`outside.rs`, `osv_scanner`: `scan` with no offline flag);
  - kubeconform downloads Kubernetes schemas from its default schema location and caches them under tangle's cache (`outside.rs`, `kubeconform`: `-schema-location=default`, `-cache`);
  - clippy runs cargo with no `--offline`, so cargo may download crates, and the build scripts and proc macros it runs may use the network (`rust.rs`);
  - `kustomize build` fetches any remote base a kustomization names (`kustomize.rs`);
  - zizmor is offline unless `online = true`; checkov runs with `--skip-download` and `--download-external-modules false`; trufflehog runs with `--no-update --no-verification`;
  - the list ends by saying that a tool tangle runs, and repository code a native linter runs (an ESLint plugin, a build script), may use the network in ways tangle does not control.

### Content sourcing

- Pages are written from the README at `HEAD` (3.1.0) and from the code. Nothing documents behaviour the code does not have.
- The README stays whole and gains one line linking to the site. It loses nothing, because:
  - tangle's own error messages cite README sections by name (`README, "Upgrading to 1.0"` and `"Upgrading to 2.0"` in `crates/tangle-external/src/sync.rs`, `owned.rs`, `ruff.rs`, `tools.rs`);
  - `scripts/set-version.py` rewrites exact-count version pins in it.
- The README and the site are therefore two copies of the reference text. Until the user decides otherwise (see Open Questions), the README is the canonical copy and a change to documented behaviour updates both. That convention is recorded as a knowledge entry when this unit is promoted.
- Contributor-facing sections (Releases, Development) stay README-only; the site links to them.
- **No literal release version in the docs.** Install and Qlty snippets use `<version>` and link to the latest GitHub release and the README's Install section, which each release bumps. The bump commit is pushed with `GITHUB_TOKEN` and marked `[skip ci]`, so it starts no workflow: a site carrying pins would always be one release behind.
- No page contains an `<!-- tangle: allow` example: in Markdown, `<!--` is the one comment opener tangle reads a directive after.

### Drift guard

Four `[[checks]]` entries in `tangle.toml`, run by the existing CI gate (`tangle check .`). One, `docs-pages-are-all-listed` (kind `parity`), holds `SUMMARY.md` to the pages on disk. The other three are of kind `coverage`:

- **rule ids**: every `id` of a `RuleInfo` const under `crates/` (23 today) is mentioned in backticks in `docs/src/**/*.md`;
- **tools**: every tool `name: "…"` in the `Tool` tables `OUTSIDE` (`crates/tangle-external/src/outside.rs`), `OWNED_TOOLS` (`sync.rs`) and `NATIVE` (`tools.rs`), 18 today, plus every tool key of `crates/tangle-external/catalog/catalog.toml` (which adds `kustomize`), is mentioned in backticks in `docs/src/**/*.md`;
- **declarative kinds**: every kind string of the `match common.kind.as_str()` arms in `crates/tangle-declare/src/lib.rs` (four today) is mentioned in backticks on the Declarative checks page. It is held to that one page because `files` and `pattern` are also selector keys and would be found anywhere.

The guard proves that every rule id, tool and check kind is mentioned on the site, so a new one cannot ship unmentioned. It does not prove that the prose about defaults, options or behaviour is still right.

### Workflow (`.github/workflows/docs.yml`)

- **Triggers:** `pull_request` and `push` to `main`, both filtered to `docs/**` and the workflow file; `workflow_dispatch`.
- **`build` job:**
  - checkout at a pinned SHA with `persist-credentials: false`;
  - download the mdBook 0.5.4 release tarball, verify it against a sha256 written in the workflow, extract it;
  - `mdbook build docs`;
  - except on pull requests, upload the Pages artifact (`actions/upload-pages-artifact`, SHA-pinned).

  The build proves that the book builds with every listed page present. It does not check links.
- **`deploy` job:** only when the ref is `main` and the event is not a pull request; `needs: build`; `permissions: pages: write, id-token: write`; `environment: github-pages`; `actions/deploy-pages`, SHA-pinned.
- Top-level `permissions: contents: read`.
- **Concurrency:** the workflow group is keyed by ref, as `ci.yml`'s is (`${{ github.workflow }}-${{ github.ref }}`), with `cancel-in-progress` true only for `pull_request` events.
  - A pull-request run never shares a group with a `main` run, so it can neither cancel nor replace a pending deploy.
  - Runs on `main` are never cancelled. A newer pending `main` run replacing an older pending one is harmless, because the newer commit holds everything the older would have deployed.

### Pages setting (outside the diff)

GitHub Pages is not enabled today. Before merge, its source is set to GitHub Actions (`gh api -X POST repos/honerlaw/tangle/pages -f build_type=workflow`); nothing is published until the workflow runs on `main`. If that call is refused, the final report names the one setting (Settings → Pages → Source: GitHub Actions) and the deploy is re-run with `workflow_dispatch`.

### Keeping the site in step with the code

At the user's request, `.claude/skills/docs-sync/SKILL.md` maps source files to pages and has each edited sentence checked against the code, and `CLAUDE.md` says to run it after any code change. This is an instruction to the model; the drift guard is what CI enforces.

### Release effect

Every commit subject on the branch is `docs:`, `ci:` or `chore:` with no `BREAKING CHANGE:` footer, and the pull request is opened with a `docs: …` title, so the merge releases nothing whichever of the two becomes the squash subject. The title does not exist until the pull request is opened, which happens after completion is verified: the ship step sets it, and the final report states it with the deploy result.

## Success criteria

1. **The book builds.** `mdbook build docs` with mdBook 0.5.4 exits 0 and writes `docs/book/index.html`; `docs/src/SUMMARY.md` lists every page in the Pages table above, and every Markdown file under `docs/src/` other than `SUMMARY.md` is listed in it.
2. **Links resolve.** In every HTML file under the built `docs/book/` except `print.html` (which repeats every page), each `href` and `src` that is relative (no scheme, not `//`, not `mailto:`) names a file that exists, resolved from that HTML file's directory, and each `#fragment` names an `id` present in the target file. `404.html` is checked with its `/tangle/` prefix mapped to the book root.
3. **Everything tangle looks for is there.** Each of these appears in `docs/src/`: every rule id `tangle rules` prints, plus `external-config` and `external-coverage`; all 19 tool names the guard reads; the four declarative kinds (`parity`, `pattern`, `coverage`, `files`).
4. **The guard holds.** `tangle check . --only declarative` exits 0. With every mention of one rule id removed from the docs it exits 1 naming that id; likewise for one tool that is not in `catalog.toml` (`clippy`), for `kustomize`, and for one declarative kind removed from the Declarative checks page.
5. **How a run executes.** The page:
   - gives the eight steps of "The run page" above in that order;
   - states that the import graph is built on demand and that a missing catalog tool is fetched during step 5;
   - carries the four scoped statements:
     - reading only;
     - repository code that runs, naming ESLint, tsc, clippy and rustfmt, saying that a cargo alias can replace the last two, and saying that the list is what was observed and not a guarantee about the other tools;
     - configuration, listing both what does not reach a run and what is still read, including `.cargo/config.toml` and Cargo's `[lints]`;
     - network, naming the first-use fetch, osv-scanner, kubeconform, cargo under clippy, kustomize and zizmor's `online` option, and saying that the list is not a sandbox guarantee;
   - has no sentence that says or implies that `tangle check` as a whole never runs repository code, never reads `node_modules`, reads only the configuration tangle writes, or never uses the network.

   Each of the four statements agrees with the source and the binary. Where the README says otherwise, the source governs, and `replan.md` records the README sentence.
6. **Command line.** Every subcommand and flag in `crates/tangle-cli/src/main.rs` and `tools.rs` appears on the Command line page, with exit codes 0, 1 and 2.
7. **No version pins.** `grep -rnE 'download/v[0-9]|--tag v[0-9]|tag = "v[0-9]|^version = "[0-9]|onerlaw[-_]tangle-[0-9]' docs/src` finds nothing, and the release tooling is untouched: `scripts/set-version.py`, `.releaserc.json` and `release.yml` have no diff.
8. **Workflow shape.** `docs.yml` has the triggers, jobs, permissions, pins, checksum step and concurrency described above; only the `deploy` job holds `pages: write` and `id-token: write`.
9. **The gate passes.** `tangle check .` reports no finding with no new `[[exemptions]]` entry, no new `exclude` and no change to `tangle-baseline.json`; that covers actionlint, zizmor and shellcheck on `docs.yml`. `cargo test --workspace` passes.
10. **README.** Its diff is one added link to the site; `python3 scripts/set-version.py 99.0.0-rc.1` still succeeds on the result.
11. **No release.** Every commit subject on the branch starts with `docs:`, `ci:` or `chore:`, and no commit message has a `BREAKING CHANGE:` footer. (The pull request title is covered by "Release effect": it cannot be checked before the pull request exists.)
12. **Configuration and the other pages are not stubs.** The Configuration page names every top-level key and table that `Config` in `crates/tangle-core/src/config.rs` deserializes. Every page holds each item its row in the Pages table names.
13. **The docs-sync skill** (added at the user's request, 2026-12-23). `.claude/skills/docs-sync/SKILL.md` exists with `name` and `description` frontmatter, says to run after any code change, and every repository path it names exists. `CLAUDE.md` tells an agent to run it after any code change and before committing.

## Open Questions

- Should the README later shrink to an overview that links to the site, making the site the single source? Not done here: error messages cite README sections, and removing the user's existing documentation was not asked for. A decision for the user after this ships.
- After merge, the final report states whether the pull request was opened with a `docs:` title, whether the deploy run succeeded and whether the site URL answers 200. Those are verified after completion and are not completion criteria.
