# Proposal: tangle-conventions-engine

**Date**: 2026-11-29
**Status**: Shipped (2026-12-04)

## Goal

tangle grows from a dependency and architecture analyzer into the single standalone conventions engine for seekless, lorestrom, onerlaw-infra and new (some Rust) repositories, with no Qlty dependency anywhere. One `tangle check` gate runs four rule families:

- **graph** rules (layers, bans, independence, cycles, coupling);
- **file-shape** rules (one-export, file length, copied code);
- **declarative** checks configured in `tangle.toml`;
- **external** rules: pinned, checksum-verified outside linters, plus each repo's native linters at its own lockfile versions.

All four share one exemption model (cited permanent suppressions and a shrink-only exact baseline) and one SARIF output. Each repo pins a tangle release by version and checksum. TypeScript, Python and Rust are supported now; more languages come as repos need them.

## Why

Every repo rebuilds the same guards by hand. Seekless carries `lint-imports`, a jscpd wrapper with its own ratchet, about 40 general convention tests, and an infra_lint harness that needs both Go and uv. onerlaw-infra runs only tflint plus bespoke scripts (`check_pools.py`, `check_cluster.py`, `check_alloy.py`), with none of checkov, kube-linter, kubeconform, pedantic zizmor, cited suppressions or a ratchet. lorestrom runs plain jscpd with no baseline.

Qlty is mostly an orchestrator. Its only analysis of its own is "smells" and metrics, and the rest is a client for Qlty Cloud, which none of these repos uses (no workflow uploads coverage or SARIF anywhere). Its diff mode also hides cross-file findings (`2026-11-29-constraint-qlty-diff-mode-hides-cross-file-findings`). With one engine pinned by version and checksum, a convention fixed once is fixed everywhere, under the same exemption rules.

This supersedes the positioning in `2026-11-29-tangle-analyzer` ("plugs into Qlty so the whole stack stays one `qlty check`"). The Qlty plugin stays as an optional convenience, but no repo may depend on it. SARIF output stays, since GitHub code scanning reads it directly. The direction was settled in an explore session in seekless; this proposal designs how to build it.

## Approach

### Architecture

- `Rule::check(&Workspace, &RuleContext)` replaces `check(&Graph, …)`. A `Workspace` holds:
  - the root and config;
  - a `FileIndex` from `git ls-files --cached --others --exclude-standard` minus `exclude`, with the existing walker as the fallback outside git or when the root itself is git-ignored;
  - a `Documents` cache: YAML (multi-document), JSON and TOML, each parsed once with line positions;
  - the import `Graph`, built lazily the first time a graph rule asks for it.
- `Finding.rule_id` becomes `String`, because declarative check ids are user-defined.
- New crates: `tangle-select` (selectors), `tangle-shape` (file-shape rules), `tangle-declare` (declarative kinds), `tangle-external` (runner, catalog, native linters).
- CLI additions: `--only <family|rule>` filters, `tangle tools fetch|verify|list`, `tangle baseline --lower`.
- Every rule runs whole-repo. There is no diff mode, because most of these rules are cross-file.

### Exemption model (every rule, every family)

- **Permanent** exemptions take one of three forms:
  - an inline `tangle: allow <rule> permanent: <reason> (<record>)` for its line and the next, or `tangle: allow-file <rule> …` for the whole file (file-level findings point at a line a header comment cannot sit above);
  - a tool's own directive: `shellcheck disable=`, `checkov:skip=` / `checkov.io/skipN`, `ignore-check.kube-linter.io/*`, `tflint-ignore`, `hadolint ignore=`, `zizmor: ignore`, `noqa`, `type: ignore`, `eslint-disable`, `biome-ignore`, `@ts-expect-error`, …;
  - a `[[exemptions]]` entry in `tangle.toml`: `{ rule, path, reason }`.

  Each must say `permanent:`, give a reason of at least 3 words that is not a placeholder (n/a, todo, tbd, …), and cite at least one existing record path under `records` (default `[".minerva/"]`). Anything else is a `suppression-uncited` finding and exempts nothing. An exemption that exempts nothing is `suppression-unused`, reported only when every rule it names ran.
- A directive counts only where it can be one: directly after a comment opener and outside a string or code span, and a Rust attribute only where the line's code begins. Otherwise tangle's own docs and tests, which spell the syntax out, read as directives.
- The suppression and baseline findings run under every `--only`, so a narrowed run cannot pass an uncited directive.
- **Pending** exemptions live in `tangle-baseline.json`, with `ratchet = "exact"` as the default.
  - Entries are `{rule, key, count}` with an optional hand-written `reason`, and the live count must equal each entry. `count` is the finding's quantity (copied tokens), or 1 per finding.
  - An unlisted key fails as new, a higher count as worsened, and a lower count as stale ("lower the baseline"), so headroom cannot accumulate.
  - A committed `ceiling` must equal the sum of the entries.
  - `tangle baseline --lower` only lowers or drops entries (and the ceiling), never adds or raises one. A cycle whose members changed without growing is re-keyed to the live cycle. Growth takes a hand edit that review sees.
  - `ratchet = "lenient"` keeps today's semantics (new and worsened fail, fixed is reported) for a repo adopting tangle on a large codebase.

### Graph rules

- **External specifiers.** Each import keeps its full external specifier (`opensearchpy`, `lucide-react-native/icons`, `posthog-js/react`, `node:fs`), not just the top-level package. Externals still do not become graph nodes, so cycles and coupling metrics are unchanged.
- **New `banned-edges` fields:**
  - `to-external`: exact or package-prefix match on the specifier.
  - `from`/`to` by dotted module name, with import-linter's "the package and its descendants" meaning, alongside path globs. This keeps submodule precision: `shared.db.session` can be banned while `shared.db.models` is not.
  - `names`: the bound import names, ESLint's `importNames`, including `default`.
  - `except`: per-ban path exemptions, ESLint's `ignores`.
  - `only`: an allow-list ban, where anything not matching is banned (externals included unless listed), for "common is a leaf".
  - `ignore`: exact edges to skip (`a.b.c -> d.e.f`, wildcards as in import-linter's `ignore_imports`).
  - `indirect`: default `true`, matching import-linter's `forbidden`. Any chain from a source to a target fails; the shortest chain is reported at its first edge, with the chain members as related locations.
- **`independence`.** A new rule takes groups of modules and fails on any chain between two members of a group.
- **Edge kinds.** All edge kinds count, as in grimp: type-only and deferred imports included. `allow-type-only` mirrors ESLint's `allowTypeImports`.

### File-shape rules

- **`one-export`.** It has two predicates that must never be unified:
  - **TypeScript** matches `agentic/one-export-per-file` exactly.
    - Counted: exported function declarations, `export const` arrow and function expressions (each declarator), classes, an `export default` of one of these, and local `export {}` lists resolved to their bindings (type exports skipped).
    - Not counted: re-exports (`export … from`), data consts, types and interfaces, wrapped inits (`memo(...)`, ternaries), and `export default ident`.
  - **Python** counts column-0 `def` and `async def` with a public name (underscore-prefixed names are private). Classes are not counted, and `__all__` is ignored.

  Both use `max = 1` (zero is fine), with exclusion globs (`**/app/**`, `**/index.ts(x)`, `__init__.py`, tests).
- **`file-length`.** Limits are set by glob: `{ paths, max, count = "all" | "code" }`. "all" counts every line, which is Python's test today and also works for `.tf`/`.sh`. "code" uses tree-sitter to skip blank and comment lines, which is ESLint `max-lines` with `skipBlankLines` and `skipComments`.
- **`copied-code`** replaces jscpd.
  - **Tokens:** tree-sitter leaf tokens with comments dropped, compared exactly, over a `min-tokens` rolling window (default 100; lorestrom uses 50).
  - **Accounting:** tokens are summed per unordered file pair, including a file paired with itself.
  - **Pairing:** deterministic. Paths are sorted and every copy is anchored to one canonical occurrence, so read order cannot change the result. All-pairs expansion, which invents phantom pairs, is ruled out.
  - **Formats:** TS↔TSX counts across formats. Language families never pair (TS/TSX/JS, Python and Rust each only with themselves): a string list spelled out in TypeScript and Python cannot be shared.
  - **Coverage (settled in phase 2):** on seekless 60b70948c, tangle finds all 5 of jscpd's baselined pairs, plus one `.ts`↔`.tsx` copy jscpd cannot see.
  - **Gate:** the exact ratchet plus a ceiling.
  - **Trust floors:** every scanned path contributes a file, and `min-files` is honoured.
  - The numbers are tangle's own, not jscpd's, so each repo re-measures its baseline at adoption.
- Shape rules are opt-in (off until `[rules.<id>]` exists), since each encodes one repo's convention. `file-length` findings carry no metric: a long file's baseline entry pins its presence, not its line count, as seekless's allowlist does.

### Declarative checks

Declarative checks are written as `[[checks]]` with `id`, `kind` and the kind's fields. **Selectors only select; they never compute.** No arithmetic, conditionals or general transforms: logic that needs them stays as the repo's own test.

- **Selectors** yield `(value, site)` items from one of:
  - a file glob, with path projections (`name`, `stem`, `dir`, `relative-to`);
  - a YAML/JSON/TOML query: JSONPath-like, with filters (`[?kind=="ScaledJob"]`), recursive search, and document selection in multi-document YAML;
  - a regex capture over file text, or over a value another selector picked (for example a `run:` body or a ConfigMap string);
  - an ast-grep-style tree-sitter pattern, or `const = "NAME"` for TypeScript, Python and Rust literal constants (strings, numbers, arrays/tuples of literals, object keys);
  - a pinned literal.

  Every selector has a `min` floor (default 1), so a check whose selector matches nothing fails rather than passing vacuously.

  As built: declarative file globs match one path component per `*` (pathlib's meaning), unlike graph and shape globs (`2026-12-04-decision-declarative-globs-match-one-path-component-per-star`). `~` takes a mapping's keys, a subtree's value is its flow form (so a pinned object compares directly), filters take `&&`, `||` and `!path` and reach through arrays, and most sides take a list of selectors, concatenated.
- **Kinds:**
  - **`parity`**: N-way agreement between selectors, as `equal`, `set-equal`, `multiset` or `subset`.
  - **`pattern`**: `forbid` or `require` a match, per file or anywhere in a file set, or `matches` to test each selected value.
  - **`coverage`**: every X is listed in Y, optionally both ways.
  - **`files`**: `forbid`, `require` or `require-in-each = "<dir glob>"`. This also covers "path bans"; import path bans stay in `banned-edges`.
- **Engines (settled in phase 3).** Documents parse with saphyr 0.4 (YAML 1.2, multi-document, marked spans; JSON parses as YAML) and toml_edit spans. Code patterns use `ast-grep-core` 0.51.3, which builds against tree-sitter 0.27 through tangle's own grammars.
- **Scope.** About 29 general seekless tests port to these kinds: the parity family, YAML-structural patterns, journal and manifest coverage, shell headers, prompt wrapping. These stay as seekless's own tests:
  - workflow-secret semantics;
  - CI skip sets;
  - schema parity (ORM introspection);
  - LFS pointers (git index);
  - marketing citations;
  - the arithmetic budgets and trigger constants;
  - the iff rules;
  - the Dockerfile stage diff;
  - computed Python values.

### External rules

- **Runner.**
  - One job pool, `--jobs` wide (default: the core count).
  - Each file is routed by the tool's own predicates (ported from seekless `discover.py`).
  - Per-file tools run in batches, and per-root or per-directory tools run as single jobs: tflint per root, zizmor on `.github`, kube-linter on one cluster directory.
  - Every tool runs one worker per job, because a tool's own workers on top of the pool oversubscribe the cores: ESLint runs without `--concurrency` and uses its content-keyed cache instead; checkov runs with `CHECKOV_PARALLELIZATION_TYPE=none` and one worker; trufflehog with `--concurrency=1` (`2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool`).
  - `TANGLE_TIMINGS=1` prints each job's time.
  - Parsers turn each tool's JSON into findings with ids `<tool>/<check>` (for example `shellcheck/SC2086`). Kubernetes findings are keyed `root#Kind/ns/name`.
- **Trust checks** (from `2026-08-20-pattern-a-check-that-cannot-fail-is-not-a-check` in seekless):
  - A tool that evaluated nothing is a tool error (exit 2). Examples: checkov's "No runners", hadolint exiting 1 with no JSON, tflint `errors`.
  - So is an exit code outside the tool's accepted set.
  - Per-tool file floors apply.
  - Every tool version has a known-bad fixture that tangle's tests assert is still flagged.
- **Native linters** (Biome, ESLint, tsc, Ruff, ty, rustfmt, clippy):
  - They run from the repo's own install (`node_modules/.bin`, the project venv, the Rust toolchain), under the repo's own config.
  - tangle checks the installed version against the lockfile (`package-lock.json` / `pnpm-lock.yaml`, `uv.lock`, `rust-toolchain.toml`).
  - A missing install is a tool error with an install hint, never a fetch or a skip.
  - A TypeScript-only repo never needs Python or uv.
- **Outside linters:** actionlint, zizmor (offline, pedantic), shellcheck, hadolint, tflint, checkov, kube-linter, kubeconform, osv-scanner and trufflehog, plus kustomize for rendering.
  - **Pins.** The catalog (`crates/tangle-external/catalog/catalog.toml`, generated by `scripts/pin-tools.py`) is compiled into tangle and pins one tested version per tool per tangle release, so repos pin tangle and tangle pins tools. A tool bump is a tangle release. Each artifact carries two sha256s: the download's (matching upstream's checksum file for 39 artifacts; tangle's own measurement for zizmor, shellcheck and kube-linter, which publish none) and the binary's, so every run re-hashes the cached binary itself (`2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle`).
  - **Sources,** tried in order:
    1. the upstream release binary, which every tool publishes for macOS and Linux on both CPUs;
    2. a PyPI wheel, where one exists (zizmor, shellcheck-py, hadolint-bin);
    3. a `go install` from the Go module proxy, the last resort, for a sandbox that blocks release downloads. It records the built binary's hash at build time, which is weaker than a catalog hash. trufflehog has no Go fallback (its module uses `replace` directives).

    checkov has no standalone binary. It installs into a `uv venv --relocatable` from a hash-locked requirements file (`--require-hashes`), and is verified by walking every installed distribution's RECORD. Only repos that enable checkov need uv.
  - **Cache and override.** Tools are cached in `TANGLE_CACHE`, else `$XDG_CACHE_HOME/tangle`, else `~/.cache/tangle`, and re-verified on every run. `TANGLE_TOOL_<NAME>` points at a prebuilt binary, which must report the pinned version. If every source fails, it is a tool error naming each failed source. `tangle tools list|fetch|verify` manage the cache.
  - **Strictness is tangle's.** Tools always run at their strictest catalog flags (all checks, lowest severity floor). tangle writes each tool's config into a per-run scratch directory, never reads a repo's tool config, and scrubs the tool's configuration variables (`SHELLCHECK_*`, `CKV_*`, `CHECKOV_*`, `TFLINT_*`, …) from its environment. Repo facts are typed `[external.<tool>]` options: actionlint `runner-labels`, kubeconform `kubernetes-version`, kustomize roots. Every check a repo turns off is a cited `[[exemptions]]` entry, and the tools' own inline directives are held to the same citation rule.
  - **Routing as built.** actionlint gets workflows only; action metadata goes to zizmor and composite `run:` steps to shellcheck, mapped back to the step's line; shellcheck also lints extensionless shebang scripts; osv-scanner gets each lockfile by name, because inside a nested worktree it walks nothing (`2026-12-04-reference-outside-linter-quirks-tangle-works-around`).
  - **checkov must account for every input.** It silently skips a workflow whose `cancel-in-progress` is an expression, so tangle hands it a copy with that value set to `true` on the same line. Every workflow, Dockerfile and rendered root holding a built-in Kubernetes object must then appear in checkov's passed, failed or skipped checks, or the run fails. Roots of only custom resources are exempt; Terraform is checked per directory (`2026-12-03-bug-checkov-skips-an-unreadable-workflow-silently`).
- **Kustomize.**
  - A root is a kustomization that no other kustomization references (`resources`, `components`, `bases`).
  - Each root is rendered once, in parallel, with the pinned kustomize, which must match the kustomize embedded in the repo's kubectl (seekless `2026-10-03-constraint-kubectl-pins-the-kustomize-lint-must-render-with`).
  - Options: `under` (where roots are looked for), `kubectl` (the version to match), `crds`, `vendored` (rendered third-party output, schema-checked only) and `min-roots`.
  - kube-linter gets all roots in one directory.
  - CRD schemas are generated from the rendered documents plus a `crds` directory and made strict: `additionalProperties: false` wherever `properties` exists, int-or-string becomes `oneOf`, `nullable` becomes a type union.
  - Not built: rendered documents as a source for declarative selectors. No ported check needed it.
- **`external-coverage`.**
  - Every tracked file of a type some catalog tool lints must be routed to at least one enabled tool, or carry a cited exemption. That covers `*.tf`, `Dockerfile*`, workflow and action YAML, `*.sh`, and Kubernetes YAML under a kustomize root or a configured k8s directory.
  - It is on whenever `[external]` is configured, and counts every configured tool even when `--only` narrows the run (`2026-12-04-pattern-a-run-filter-must-not-narrow-meta-findings`).
  - A tool configured with nothing to lint is a run error.
  - Orphan YAML beside a kustomization that never names it fails too.

### Distribution

- GitHub release tarballs, plus a `SHA256SUMS` file whose name contains no OS or CPU string, so Qlty still picks the tarball.
- npm platform packages (optional dependencies, as Biome ships) and a PyPI wheel (as Ruff ships). Each repo pins tangle in a lockfile it already trusts, with integrity hashes that seekless's `test_supply_chain_pins` can read: a TypeScript repo through npm, an infra/Python repo through uv. Both registries are reachable from the Claude cloud sandbox, where GitHub release downloads are blocked.
- **Names and publishing (decided).** npm: `@onerlaw/tangle` with platform packages `@onerlaw/tangle-<os>-<cpu>`; PyPI: `onerlaw-tangle` (bare `tangle` is taken on both). `release.yml` publishes with OIDC trusted publishing and no stored tokens; the user registers the workflow as a trusted publisher on npmjs.com and pypi.org before the first publish.
- `scripts/package.py` builds the npm packages and the wheel from a binary with the standard library only (no maturin). The wheel is scripts-only, with fixed zip timestamps and `manylinux_2_17` / `musllinux_1_1` tags for the static musl binary. `scripts/package-smoke.sh` installs both in CI.
- tangle's own CI dropped Qlty and `.qlty/`. One job runs the tests (with `TANGLE_FETCH_TESTS=1`), then `tangle check .`: its own rules plus rustfmt, clippy, actionlint, zizmor, shellcheck, osv-scanner and trufflehog, with the tool cache keyed on the catalog. The Qlty plugin stays for consumers.

### Non-goals

- Per-function lint (`max-lines-per-function`, `complexity`, `max-params`), which stays in ESLint and Ruff.
- JSX- and type-aware rules, which stay in `@onerlaw/agentic-eslint-plugin`; porting them to tree-sitter without types would make them blinder. tangle runs ESLint, so they still run under the one gate.
- Repo-specific logic, which stays as each repo's own tests: in seekless that is about 60 of 121 convention tests (deploy shapes, reader policies, registry retention, the Grafana stack) and the logic-heavy general tests listed above.
- The visual-coverage guards (`test_every_web_surface_is_screenshot_checked.py` and siblings). **Decided: they stay in seekless.** They count overlays per instance through a source masker and the app's own overlay vocabulary, and their mutation suites test private helpers.
- Repo-local script or WASM rules, and computation in selectors.
- Cross-language edges, function-level graphs and macro expansion (unchanged from the earlier unit).
- Qlty Cloud.

### Constraints carried

- **A stock rule is never a drop-in for a bespoke guard** (seekless `2026-08-06-constraint-off-the-shelf-lint-rules-differ-in-both-directions`). Every port needs proof from both sides: the mutations the old guard caught are still caught, and the clean repo stays clean. A negative probe counts only if the same input fails when the property is violated.
- **Whole-repo gate**, never diff mode.
- **A TypeScript-only repo never needs Python or uv** to run tangle.

## Success criteria

- `cargo test --workspace` and `cargo clippy --all-targets -- -D warnings` pass. Every ported guard has a two-sided fixture matrix: each historical mutation is caught, and each legal form or exempted file stays clean.
- tangle checks itself in CI with no Qlty: its own graph, shape and declarative rules, plus actionlint, zizmor, shellcheck, osv-scanner, trufflehog, rustfmt and clippy, all run through `tangle check`.
- Before each phase ships, tangle runs against a scratch copy of seekless. The clean copy gives exactly the expected findings, and every listed mutation for that phase's guards is caught. The run is recorded in the scratchpad.
- In lorestrom, `tangle check` runs to completion with no Python, uv or Go on `PATH`.
- Performance on seekless, on an 8-core runner:
  - graph, shape and declarative rules together finish in 15 s or less;
  - `copied-code` takes no longer than jscpd's ~25 s;
  - the full check with native and outside linters takes no longer than the current check step (102–137 s).
- A tampered cached tool, or a download whose sha256 differs from the catalog, fails both `tangle tools verify` and `tangle check`.

## Results

Measured before each phase shipped (details in `archive/scratchpad.md`):

- **Phase 1** (#6). On seekless 60b70948c the 6 import-linter contracts and 5 ESLint blocks give 0 findings in 1.9 s (17,133 modules, 58,232 edges). 18 of 18 planted violations are caught, and the broken-contract set matches `lint-imports` on all 10 cases. The npm and PyPI packages install with lockfile hashes from locally built tarballs and wheels. **Not yet met:** a pre-release installing from the registries, which waits on the user registering the trusted publishers and pushing a release tag.
- **Phase 2** (#7). one-export matches ESLint on a 29-case matrix and on seekless (the same 20 files, same counts), and matches `test_one_export.py` on 1,697 files. file-length agrees with ESLint `max-lines` on 10,858 files. copied-code finds all 5 of jscpd's baselined pairs in 2.3 s, against jscpd's ~25 s. The seekless clone is clean against a fresh baseline, with 15 of 15 cases right; lorestrom is clean, 3 of 3 plants are caught, and it runs with only `git` on `PATH`.
- **Phase 3** (#8). 57 checks replace about 41 seekless pytest functions, and all 58 historical mutations are caught. Graph, shape and declarative rules take 5.1–5.5 s. The native linters run in 82 s cold and 28 s warm, against about 140 s cold and 82 s warm today.
- **Phase 4.**
  - Every outside tool flags its known-bad fixture: 15 rule/file pairs in a test CI runs.
  - A tampered download, binary or cache entry, or an override at the wrong version, fails `tools verify` and `check`.
  - The seekless infra port is clean, with 19 of 19 mutations caught.
  - The full seekless check takes 81.7 s cold and 26.0 s warm, against 102–137 s.
  - On onerlaw-infra the full catalog runs in 7.4 s, and all 209 raw findings are triaged (`2026-12-04-reference-what-adopting-tangle-leaves-in-each-consumer-repo`).
  - tangle checks itself with 0 findings and no Qlty.

## Phases

Four phases, past the soft ceiling of three, because each one retires a separate seekless toolchain: `lint-imports` and the ESLint import bans; jscpd and the shape tests; the general convention tests and `npm run check`'s native linters; infra_lint plus the Go toolchain. Each phase is followed by a small adoption unit in seekless, done there as a separate unit.

1. **Workspace, distribution and graph bans.** The `Workspace` refactor and `String` rule ids, full external specifiers, the new `banned-edges` fields (`to-external`, module names, `names`, `except`, `only`, `ignore`, `indirect`), the `independence` rule, and npm, PyPI and `SHA256SUMS` publishing. Success:
   - Fixtures cover all 6 seekless import-linter contracts and the 5 ESLint `no-restricted-imports` blocks: indirect chains, submodule precision, the one `ignore` edge, banned externals (`opensearchpy`, `asyncpg`), `importNames`, type-only allowance, exact package subpaths, and "common is a leaf".
   - On a seekless copy, the result is clean and each contract's planted violation is caught.
   - A tangle pre-release installs from npm and from PyPI with lockfile hashes.
2. **Exemptions and file shape.** Cited permanent suppressions, the exact ratchet with a ceiling, `baseline --lower`, `one-export` (both predicates), `file-length`, and `copied-code`. Success:
   - Seekless's 23 copied-code comparator cases are ported; all 6 read orders give one report; the known-copy fixtures are caught.
   - TypeScript `one-export` matches `agentic/one-export-per-file` on a mutation matrix, and Python matches `test_one_export.py`.
   - The seekless and lorestrom copies are clean against freshly measured baselines.
3. **Declarative kinds, runner and native linters.** `tangle-select`; the `parity`, `pattern`, `coverage` and `files` kinds; selector floors; the runner pool; and Biome, ESLint, tsc, Ruff, ty, rustfmt and clippy at lockfile versions, with their suppression directives held to the citation rule. Success:
   - About 29 portable seekless tests are expressed in a seekless `tangle.toml`, each with its historical mutation caught.
   - `npm run check`'s parts run through `tangle check` on the seekless copy, no slower than today.
4. **Outside linters and infra policy.** The fetched-tool catalog with its sources, checksums and cache; the 10 linters plus kustomize; CRD schemas; `external-coverage`; and tangle's own CI dropping Qlty. Success:
   - Every tool's known-bad fixture is flagged.
   - On the seekless copy, tangle reproduces infra_lint's clean result with `pending.txt` empty, and the full check meets the performance criterion.
   - On onerlaw-infra, the full catalog runs and every finding is triaged.

## Open Questions

- **Sandbox reachability.** Can a Claude cloud session reach npm, PyPI and proxy.golang.org? Verify once in phase 1 (npm and PyPI) and once in phase 4 (the Go proxy). *Phase 4:* not verifiable from a local session. The Go proxy is now only the third source (after the release binary and a PyPI wheel), and every catalog tool has a release binary for each supported platform, so a session that reaches GitHub releases never needs it.
- **Upstream checksums.** *Settled in phase 4:* every catalog tool publishes per-platform release binaries for macOS and Linux on both CPUs. Seven publish checksum files (actionlint, hadolint, tflint, kubeconform, kustomize, osv-scanner, trufflehog; 39 artifacts verified against them). zizmor, shellcheck and kube-linter (sigstore bundles only) publish none, so their 12 artifacts carry tangle's own measured sha256 (`checked = "measured"` in the catalog). See `.minerva/knowledge/2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle.md`.
