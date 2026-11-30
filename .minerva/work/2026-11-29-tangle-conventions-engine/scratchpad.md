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
