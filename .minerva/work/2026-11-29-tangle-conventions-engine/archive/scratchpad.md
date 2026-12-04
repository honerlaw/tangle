# Scratchpad: tangle-conventions-engine

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Phase 1 log

- **Graph bans, design choices made while building** (routine, inside the approved approach):
  - Module names use separate keys `from-modules` / `to-modules` (not mixed into the `from`/`to` globs), so a name can never be misread as a glob.
  - `to-external` entries: `pkg` matches that exact specifier, and `pkg/**` matches the package plus its subpaths. Python dotted names and Rust `::` paths are normalized to `/`.
  - `names` only applies with `indirect = false`, and a config without it is an error. A whole-module import (namespace, `export *`, `require`, `import()`, side effect) always counts as taking a banned name. That is stricter than ESLint for side-effect imports and `require`.
  - `allow-deferred` was added because seekless's real tree showed ESLint `no-restricted-imports` never sees `import()`. The posthog provider's lazy import is the sanctioned route, and 18 test files `await import("react-native")` inside mock factories. ESLint ports set `allow-deferred = true`; import-linter ports leave it off, since grimp counts deferred imports. → promoted to .minerva/knowledge/2026-11-30-constraint-eslint-restricted-imports-sees-only-static-imports.md
  - Type-only status comes from tangle's inference, not only from `import type` syntax. An untagged import used only as a type counts as type-only under elision, which is less strict than ESLint's `allowTypeImports`, and that matches the stated reason in seekless (no module edge).
  - Floors: a `from`/`to`/`only`/independence entry that matches no module is a config error, and so is an `ignore` that matches no import (as in import-linter). `except` has no floor, because an unused exemption exempts nothing.
  - An `ignore` edge leaves the ban's graph entirely, as in import-linter. Chains through it also pass. Verified: lint-imports agrees (IL5-ignored below). → promoted to .minerva/knowledge/2026-11-30-constraint-import-linter-ignore-removes-the-edge-from-the-contract-graph.md
  - Indirect findings come one per (from entry, to entry), at the shortest chain, with members = every source module that has a chain. Fingerprints use a single `chain:from->to` part, because `fingerprint()` sorts its parts and two separate parts would make a→b and b→a collide. → promoted to .minerva/knowledge/2026-11-30-pattern-ordered-fingerprint-keys-must-be-a-single-part.md
- **File index:** uses `git ls-files --cached --others --exclude-standard`. It falls back to the walker when the root is git-ignored, because CLI tests build projects under `target/tmp`, where ls-files returns nothing.
- **Seekless check, 2026-11-30, at seekless 60b70948c** (config: scratchpad `seekless-tangle.toml`, scripts `mutate-seekless.sh` and `compare-lint-imports.py`):
  - Real tree: 0 findings for the 6 import-linter contracts plus the 5 ESLint blocks. The graph has 17,133 modules and 58,232 edges; the check took 1.9 s.
  - Scratch clone: 18 of 18 planted violations caught (every contract, and every ESLint block's paths, names, namespace, subpath and builtin cases).
  - Compared with `lint-imports`, the clone gives the same broken-contract set on all 10 cases, including the clean tree and the ignored edge. → promoted to .minerva/knowledge/2026-11-30-pattern-port-an-import-contract-by-diffing-broken-sets-against-the-original.md
- **Distribution:**
  - `scripts/package.py` builds the npm platform packages, the root package and wheels from a binary, using the standard library only. It does not use maturin, so CI needs no extra tool pin.
  - The wheel is scripts-only (`.data/scripts/tangle`) with fixed zip timestamps. Linux wheels carry `manylinux_2_17` and `musllinux_1_1` tags, because the binary is static musl.
  - Verified locally (macOS arm64): `npm install` of the two tarballs records sha512 integrity, and `npx tangle` passes exit codes through. `uv sync` from the wheel records sha256 in uv.lock, and `twine check` passes.
  - `scripts/package-smoke.sh` repeats this in CI.
- **Still the user's to do before the phase 1 success criterion "a pre-release installs from npm and PyPI" can be met:**
  - Register `honerlaw/tangle`, workflow `release.yml`, environment `release` as a trusted publisher on npmjs.com (for `@onerlaw/tangle` and the four `@onerlaw/tangle-<os>-<cpu>` packages) and on pypi.org (a pending publisher for `onerlaw-tangle`).
  - Bump the workspace version, for example to `0.2.0-rc.1`; the release job checks that the tag matches.
  - Push the tag.
- **Deferred to phase 3:** the `Documents` cache (YAML/JSON/TOML) in `Workspace`. Only declarative and external rules read it, and the YAML parser choice is a phase 3 open question.
- **Sandbox reachability is still open.** A "remote" probe agent actually ran on the local Mac (`Darwin arm64`), so its results show only that the local network reaches npm, PyPI, the Go proxy and GitHub releases. They say nothing about the Claude cloud sandbox. To settle it, run the same curl probes from a real cloud session.

## Phase 2 log

- **Exemptions (core `exempt.rs`), design choices inside the approved approach:**
  - An inline `tangle: allow <rule>[, <rule>] permanent: <reason> (<record>)` covers findings of its rules on its own line or the next.
  - It counts only directly after a comment opener and outside a string or code span, judged by an odd count of unescaped `"` or backticks before it. Without that, tangle's own docs and tests (which spell out the syntax) read as directives. → promoted to .minerva/knowledge/2026-12-01-decision-permanent-exemptions-cite-a-record-and-must-exempt-something.md
  - An uncited exemption exempts nothing and is reported as `suppression-uncited`.
  - An exemption that exempts nothing is `suppression-unused`, reported only when all its rules ran (so `--only` never makes one look unused).
  - Rule-native directives (`noqa`, `eslint-disable`, …) wait for phase 3/4, when tangle runs those tools.
- **Baseline v2:**
  - Entries are `{rule, key, count}`; `count` is the sum of `Finding.quantity` (copied tokens), or 1 per finding.
  - Exact mode also holds the metric: higher fails as worsened, lower as stale.
  - A cycle whose members changed but did not grow is stale, and `--lower` re-keys it to the live cycle. Without this, an improvement would need a hand edit that looks like growth.
  - The `baseline` rule id carries both stale entries and ceiling mismatches.
  - v1 files still load (serde aliases `rule_id` / `fingerprint`).
  - Entries carry an optional hand-written `reason`, kept through `--lower` and through a full `tangle baseline` rewrite. Seekless's copied-code baseline gives every accepted pair a reason.
  - `--lower` also lowers `[baseline.ceiling]` in place (toml_edit), never raising it. → promoted to .minerva/knowledge/2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet.md
- **`file-length` findings have no metric.** A metric would let lenient mode flag growth, but every edit of a long file would move its exact entry. This matches seekless's allowlist, which pins presence, not line counts.
- **Shape rules are opt-in** (off until `[rules.<id>]` exists): each one encodes one repo's convention.
- **one-export TS, checked against the real rule** (`@onerlaw/agentic-eslint-plugin` 0.2.0, ESLint 9.39.4):
  - A 29-case matrix is committed as `crates/tangle-shape/tests/fixtures/one-export-ts/` with ESLint's own counts. The counts were measured by appending a sentinel export, so 0 and 1 show.
  - The one miss on the first pass: ESLint also counts exports inside a `namespace` body. Fixed.
  - On seekless 60b70948c (the rule's files and ignores, with no allowlist), ESLint and tangle flag the same 20 files with identical counts: ESLint 10.2 s, tangle 1.7 s. → promoted to .minerva/knowledge/2026-12-01-pattern-read-a-lint-rules-exact-count-with-a-sentinel.md
- **one-export Python:** tangle and `test_one_export.py`'s regex give identical per-file counts on all 1,697 pipeline files that have one.
- **file-length:**
  - `count = "code"` agrees with ESLint `max-lines` (skipBlankLines, skipComments) on 10,858 seekless TS files.
  - It differed in two ways first:
    - `global.d.ts` is git-ignored, so tangle never reads it. This is by design.
    - A file with NUL bytes. Tree-sitter's lexers treat NUL as end of input, which ended a comment early. NULs are now replaced with spaces before parsing (same width). → promoted to .minerva/knowledge/2026-12-01-constraint-tree-sitter-ends-a-comment-at-a-nul-byte.md
  - `count = "all"` agrees with `str.splitlines()` on all 2,167 pipeline `.py` files.
- **copied-code on seekless (jscpd's scanned paths and ignores, ts/tsx/py, 100 tokens):**
  - 2.3 s at 169 MB RSS, against jscpd's ~25 s.
  - It finds all 5 pairs in seekless's jscpd baseline, which settles the proposal's open question on copied-code coverage.
  - Plus one real TS↔TSX copy (`use-recruiter-chat.ts` / `recruiter-chat-context.tsx`), which jscpd never compares across formats.
  - The first run also paired `build-location-fields.ts` with `_us_states.py`: the same state-name list, but code cannot be shared across languages. Tokens now carry their language family (TS/TSX/JS together; Python; Rust), so windows never match across families. → promoted to .minerva/knowledge/2026-12-01-decision-copied-code-anchors-to-the-first-copy-within-a-language-family.md
- **`tangle: allow-file`** was added after the first CLI test: `one-export` points at the extra export, so a header comment could not reach it.
- **Meta findings run under every `--only`.** `suppression-*` and `baseline` once dropped out under `--only shape`, and an uncited directive passed.
- **`paths = ["."]`** expanded to `./**`, which matches nothing, so the lorestrom run errored. `.` now means the whole project and a leading `./` is dropped.
- **Seekless phase 2 check, 2026-12-01, at seekless 60b70948c.** The config is the scratchpad's `seekless-phase2.toml`, and the mutation script `mutate-phase2.sh`.
  - The ported config agrees with today's gates:
    - TypeScript file-length: 0 findings (ESLint passes).
    - Python file-length: 21 findings, all on the test's allowlist. 4 allowlist entries no longer violate.
    - one-export: 20 findings, all on ESLint's `allow`. 6 `allow` entries no longer violate.
    - copied-code: 6 pairs.
  - The three shape rules took 3.0 s. A full check with the phase 1 bans plus the phase 2 shape rules took 4.4 s on 8 cores (criterion: 15 s or less).
  - Scratch clone with a freshly measured baseline: clean, then 15 of 15 cases right.
    - Caught: second exported arrow; local export list; a baselined file gaining a third export (worsened); second public Python def; a TS file growing past 200 code lines; a Python file growing past 200 lines; a new copied pair (an untracked file); a baselined pair growing; a baselined pair shrinking (stale); an uncited inline allow.
    - Clean: data and type exports; a re-export; a private def and a class; comments and blank lines in TS; growth of a file still under the cap.
- **Lorestrom phase 2 check, 2026-12-01, at lorestrom 0cf6261.**
  - one-export and max-lines agree with ESLint (`allow: ["/index.ts"]`, same ignores): 0 findings each. ESLint also linted the git-ignored `.lorestrom/worktrees/`, which tangle never reads.
  - copied-code at 50 tokens finds one copy jscpd misses: a 51-token session setup shared by `apps/server/test/e2e.test.ts` and `webhooks.test.ts`. It is real, and tangle's template-string tokens are finer than Prism's.
  - The full check against a fresh baseline is clean in 0.38 s, with only `git` on `PATH` (no sh, Python, uv, Go or Node).
  - A clone with 3 planted violations (second export, a file past 200 code lines, a new copied file): 3 of 3 caught, and clean after reverting.
- **For the seekless adoption unit:**
  - The 10 stale allowlist entries drop out with a fresh baseline.
  - The copied-code ceiling is re-measured: 843 tangle tokens over 6 pairs, against jscpd's 1031.
  - Decide per allowlist entry: an `[[exemptions]]` entry with a cited record, or a pending baseline entry.

## Phase 3 log

- **Engines (the proposal's open questions):**
  - YAML/JSON: saphyr 0.4.1 (`MarkedYamlOwned`, YAML 1.2). JSON parses as YAML 1.2; TOML uses toml_edit spans. Every node carries a 1-based line.
    - A block scalar's (`run: |`) span starts at its indicator, so its first content line is the indicator's line + 1.
  - Code patterns: ast-grep-core 0.51.3 builds against tree-sitter 0.27 with tangle's own grammars (`impl Language` for a `Grammar(Lang)` wrapper). Python and Rust need the `µ` expando char.
  - Python cannot spell an argument after a keyword argument, so `f($$$A, host=$V, $$$B)` never matches. "Passes `host=` anywhere" is `f($$$ARGS)` with `where = { ARGS = '(?:^|,\s*)host\s*=' }`. → promoted to .minerva/knowledge/2026-12-01-constraint-a-python-pattern-cannot-follow-a-keyword-argument.md
- **Selector design:**
  - Declarative globs are per component (`*` stays in one directory); shape and graph globs keep `*` crossing `/`. Without this, `packages/*` matched `packages/a/src`.
  - `~` takes the keys of the node it follows (`$.mapping~`); the classification report's `.*~` notation was wrong for that.
  - A subtree's value is its flow form (`{name: api}`), which made "compare a YAML object to a pinned one" (the report's [OBJ]) free.
  - Filters gained `&&`/`||`, `!path`, and paths through arrays. Sides, `items`, `in`, `forbid` and `require` take a list of selectors (concatenated). Parity gained `multiset`; pattern checks gained `matches` for testing each value.
- **Native linters on seekless 60b70948c** (8 cores; config is `[external.*]` in `seekless/tangle.toml` here):
  - `--concurrency=auto` on ESLint oversubscribes the pool: root ESLint takes 52 s alone with it and 58 s without, but 130 s beside the other jobs. Dropped. → promoted to .minerva/knowledge/2026-12-01-constraint-a-linters-own-workers-oversubscribe-a-shared-pool.md
  - `expo lint` caches ESLint results (`.expo/cache/eslint/`); that is why it took 3.4 s, against 61 s uncached. tangle now passes `--cache --cache-strategy content` (keyed on content and config, so CI's fresh checkout reuses it if cached).
  - `expo lint` lints only `src`, `app` and `components` and fails on warnings, so ESLint roots take `{ dir, paths, warnings }`. Plain `eslint .` and `biome check` pass with warnings, so only errors are findings by default.
  - Root `eslint .` walked the nested `.claude/worktrees` and `.minerva/worktrees` (git-ignored), linting other checkouts. tangle passes `--ignore-pattern` for every directory git ignores and drops reports outside the workspace.
  - **Result: biome, ESLint ×2, ruff, ruff format, tsc ×6 and ty**:
    - tangle, cold: 82 s, against about 140 s today cold (the sequential parts, with `expo lint --no-cache`);
    - tangle, warm: 28 s, against 82 s today warm.
    - ESLint and Biome give 0 findings, matching today's clean exits.
  - tsc's 422 findings all come from stale `dist/` builds (`common/dist` Nov 25, `contract/dist` Apr 15). A repo builds its deps first, as seekless's `typecheck` script does; tangle never builds.
  - Two tsconfigs over the same `src/` reported each error twice; identical reports are deduped.
  - 318 `suppression-uncited` directives on seekless today: the adoption unit baselines them.
  - `buf lint` and `db:manifest:check` are not native linters; they stay as scripts.
- **Directives:** a Rust attribute counts only where the line's code begins; a JS directive only after a comment opener. Without that, tangle's own doc comment and a test's string literal read as `#[allow(` directives. Run on tangle itself with `[external.rustfmt]` and `[external.clippy]`, two real uncited allows remain (`large_enum_variant` in tangle-declare, `too_many_arguments` in bans.rs). tangle's own `tangle.toml` does not enable those tools, because CI already runs clippy.
- **Seekless declarative ports** (`seekless/tangle.toml` and `seekless/mutate.py` in this unit, run at seekless 60b70948c on a `git clone --depth 1`):
  - 57 checks replace about 41 pytest functions across 25 convention test files.
  - All 58 historical mutations are caught (`mutate.py`: clean, each mutation fails with its check's id, restored clean).
  - Graph + shape + declarative together: 5.1–5.5 s on 8 cores (criterion: 15 s or less). The secret scan over every file is the largest share.
  - Plants the classification report got wrong: `"aerospace"` was already in the JEV vocabulary. Also, emptying a coverage `in` side trips its floor (exit 2), so the playwright digest check's `in` takes `min = 0` and reports a finding instead.
  - `no-committed-secrets` excludes `test_no_committed_secrets.py`, whose fixtures are example credentials; the adoption unit deletes that file.

## Phase 4 log

- **Catalog sources (settles the upstream-checksums open question).** Every tool publishes per-platform
  release binaries for macOS and Linux on both CPUs. Upstream checksum files: actionlint, hadolint,
  tflint, kubeconform, kustomize, osv-scanner, trufflehog (39 artifacts verified against them). None:
  zizmor, shellcheck, kube-linter (sigstore bundles only) — 12 artifacts whose sha256 is tangle's own
  measurement (`checked = "measured"` in the catalog). PyPI wheels exist for zizmor, shellcheck-py
  (no linux-aarch64), hadolint-bin; actionlint-py ships only an sdist. trufflehog has replace
  directives, so no `go install` fallback for it. `scripts/pin-tools.py` regenerates the catalog with
  curl (python.org's Python has no CA bundle, so urllib failed).
- **The catalog stores two hashes per artifact**: the download's (matches upstream's file) and the
  binary's, so `tools verify` and every `check` hash the cached binary itself (all 11 verify in ~1.7 s,
  checkov's ~100-distribution venv by walking every RECORD). A `go install` build records its own
  hash at build time (weaker: an attacker editing both passes) — documented.
- **checkov venv must be `uv venv --relocatable`**: built in a temp dir and renamed into place, a
  plain venv's scripts kept the temp path in their shebang (exit 126).
- **kustomize release binary embeds api/kyaml of its own tag** (`go version -m` shows `(devel)`:
  built from the repo's go.work), so the seekless MVS trap (api newer than the binary) does not apply
  to a release download. kubectl→kustomize table read from proxy.golang.org: 1.33→5.6.0,
  1.34/1.35→5.7.1, 1.36/1.37→5.8.1.
- **osv-scanner inside a nested git worktree walks nothing** (`Starting filesystem walk for root: /`,
  1 dir visited): it applies the enclosing repo's ignore rules, and the parent ignores
  `.minerva/worktrees/`. tangle hands it each lockfile by name instead (`--lockfile=`).
- **actionlint parses an `action.yml` handed to it as a workflow** ("jobs section is missing"): it
  gets workflows only; action metadata goes to zizmor and composite `run:` steps to shellcheck.
- **seekless infra on the clone (60b70948c):** with infra_lint's standing exemptions as 8
  `[[exemptions]]` (135 findings exempted), the clone is clean in 5–12 s (checkov's 6 runs dominate,
  ~10 s each, in parallel). Only extra findings: 4 × SC1091 in husky's generated `.husky/_/*` hook
  scripts — tangle lints extensionless shebang scripts, infra_lint linted only `*.sh`. 18/18 planted
  violations caught (`seekless/mutate-infra.py`), including the CRD-schema and core-schema
  kubeconform plants, the kustomize orphan, the kubectl parity and root-floor run errors. One
  plant had to change: `runAsNonRoot: false` passes checkov because the container sets
  `runAsUser: 10001`; `allowPrivilegeEscalation: true` (CKV_K8S_20) is the honest probe.
- **tangle itself under strict outside linters**: 103 findings — SC2250/SC2292/SC2312 in the two
  smoke scripts and release.yml's `run:` blocks (Qlty ran shellcheck at default severity), zizmor
  pedantic (anonymous-definition, concurrency-limits, superfluous-actions, one template-injection in
  release.yml), and two trufflehog false positives (the seekless mutation harness's fake GitHub PAT,
  a SentryToken match inside checkov's requirement hashes).
- **checkov skips a workflow it cannot read, silently** (no parsing error, nothing evaluated): 3.3.29
  drops any workflow whose `cancel-in-progress` is an expression. Seekless's `ci.yml` and `infra.yml`
  were never checked by infra_lint's checkov for this reason, and all four of onerlaw-infra's
  workflows. Found because onerlaw-infra's run tripped the framework-level "evaluated nothing" guard.
  tangle now (a) hands checkov a copy of each workflow with that scalar set to `true` on the same
  line, and (b) requires every workflow, Dockerfile and rendered root holding a built-in object to
  show up in checkov's report (passed, failed or skipped) — which also meant dropping `quiet: true`
  from tangle's checkov config, since quiet drops passed checks. Roots of only custom resources
  (seekless's ScaledJobs and DopplerSecrets) legitimately get no checkov check. New mutation
  `checkov-gha-in-ci-yml`: 19/19 caught.
- **checkov's own parallel runner** starts `os.cpu_count()` workers per job; six checkov jobs beside
  ESLint and tsc pushed the load average to 18 on 8 cores and the cold seekless check to 144 s.
  `CHECKOV_PARALLELIZATION_TYPE=none CHECKOV_WORKERS_NUMBER=1` per job (and trufflehog
  `--concurrency=1`): checkov jobs went from ~10 s to 3–7 s.
- **Full seekless check (performance criterion)** in the real checkout at a2e8ee25c, 8 cores, graph +
  shape + declarative + native + every outside linter (`p4/seekless-full.toml`, built from this unit's
  `seekless/tangle.toml`, phase 3's native config and `seekless/tangle-infra.toml`): **81.7 s cold**
  (ESLint caches moved aside), **26.0 s warm**, against today's 102–137 s. Critical path: frontend
  ESLint cold, 73.5 s. Findings: 761, all pre-adoption kinds (tsc's stale `dist/` 333, uncited
  directives 318, graph/shape 110); none from outside linters.
- **onerlaw-infra (b52870c), full catalog — triage.** 7.4 s. hadolint and osv-scanner are not
  configured (no Dockerfile, no lockfile: tangle refuses a tool with nothing to lint). Raw run: 209
  findings. Dispositions:
  - *Config facts* (go in its tangle.toml): checkov `may-evaluate-nothing = ["terraform"]` (no
    checkov check exists for `digitalocean_kubernetes_cluster`/`_node_pool`, its only resources);
    kustomize `under = ["k8s"]` (kit/ is a `__PLACEHOLDER__` template; its CI renders it through
    `new_app.py` and checks the result — linted raw, kubeconform rightly rejects
    `containerPort: __METRICS_PORT__`); `vendored = ["k8s/addons"]` (helm output from `render.sh`:
    140 findings in KEDA, ingress-nginx, metrics-server, Doppler, Alloy charts, schema-checked only).
  - *Citation home* (17): its 9 inline checkov/kube-linter suppressions cite seekless's
    `.minerva/knowledge/2026-10-03-decision-cluster-hardening-exemptions.md`, which does not exist in
    onerlaw-infra (the platform moved from seekless; its records are cross-repo or in Lorestrom);
    3 `# shellcheck disable=SC2016` in k8s.yml / k8s-tunnel carry a reason but no `permanent:` and no
    record. Adoption decides where onerlaw-infra's decisions live (`records = [...]`) and re-cites.
  - *Covered by seekless's standing exemptions once cited locally* (32): CKV_K8S_11 ×6,
    minimum-three-replicas ×6, no-node-affinity ×6, required-annotation-email ×6,
    required-label-owner ×6, zizmor/self-repository ×2.
  - *Real, new* (11): grafana's two sidecars (`watch-app-alerts`, `watch-app-dashboards`) have no
    liveness/readiness probe (kube-linter ×4, CKV_K8S_8/9 ×2 on the Deployment); CiliumNetworkPolicy
    `grafana-to-kube-api` has no schema (DOKS installs Cilium; vendor its CRDs as seekless does in
    `infra/lint/crds`) — today it is never schema-checked; SC2310 ×2 at `bootstrap_app_db.sh:37`
    (a function in `if !` runs without `set -e`; the comment above shows the read-first design, so
    likely a cited suppression); trufflehog Postgres at `tests/test_bootstrap_app_db.py:81` is a
    test DSN at `db.example` — exempt by path with a cited reason.
- **Phase 4 verification (final binary):** `cargo test --workspace` with `TANGLE_FETCH_TESTS=1` (every
  outside tool flags its known-bad fixture: 15 rule/file pairs, composite-step line mapped back) and
  clippy pass; the tamper tests (a bad download sha256, a bad binary sha256, a missing member, a
  tampered cache entry failing `tools verify` with 1 and `check` with 2, an override at the wrong
  version) need no network. `tangle check .` on tangle itself: 0 findings with rustfmt, clippy,
  actionlint, zizmor, shellcheck, osv-scanner and trufflehog — Qlty is gone from CI. Seekless infra
  harness: 19/19.
