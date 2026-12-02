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
