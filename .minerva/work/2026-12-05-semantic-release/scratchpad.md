# Scratchpad: semantic-release

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

## Decisions 2026-12-05
- [reviewed — clean] scope check: one unit, one PR (tier: reviewer — scrutiny: high blast radius, rewrites the publishing pipeline; parallel wave). Skeptic: blast radius holds in form but is mitigated (npm/PyPI never published; merge of a `ci:` PR releases nothing; recovery by re-run). Six non-blocking notes (advisory gate, osv tree, README pins, dispatch is no retry, GITHUB_REF_NAME sites, pre-releases) carried to the approach/whole-proposal gates.
- [reviewed — folded] approach: A (semantic-release in release.yml, commit-back via exec + git, downstream jobs in the same workflow) over B tag-only, C PAT-triggered, D nightly (tier: reviewer — scrutiny: genuine ambiguity A vs B; parallel wave). Blocking C1: semantic-release core pulls @semantic-release/npm → bundled npm with tar/glob/minimatch (24 advisories), so osv-scanner could never reach 0. Folded: tooling in tools/release/ with npm overrides stubbing @semantic-release/npm and /github (only named as defaults, never loaded with our plugin list) → 244 packages, npm audit 0, no exemption. Also folded C2 tag dispatch, C3 lock-in recorded, C4 separate commits.yml with `edited`, C5 provenance documented, C6 every GITHUB_REF_NAME site, C7 README pins/setup-node cache/0.x→1.0.0.
- [rechecked — clean] approach: fold-audit addressed C1–C7, verified tangle's osv-scanner job at 0 on the lockfile; two low new notes (stubs exporting {} fail silently; odd lockfile paths for file: overrides) folded anyway: stubs throw on load, CI runs a clean npm ci.
- [reviewed — clean] whole-proposal (restart): first-wave review discarded as stale — the approach fold rewrote ## Goal and ## Success criteria (it had also found the osv blocker). Re-dispatched on the merged draft (tier: reviewer; parallel wave restart). Skeptic reproduced the local release run (no release on main; feat → 0.2.0 commit+tag+outputs, cargo metadata --locked at tag), clean npm ci, osv/trufflehog/actionlint/zizmor/shellcheck at 0 on a drafted workflow. Non-blocking notes included: revert → patch documented, squash title sets the version, CI npm ci under the release job's setup-node, npm's two-day first-publish window, qlty-smoke.sh plugin version bumped, criteria cover the dispatch path and the set-version round trip.

## Work notes
- semantic-release 26 needs Node ≥ 26.13; 25.0.9 runs on Node 24 (the npm job's existing Node), so the tooling pins 25.0.9.
- `cargo metadata --locked --offline` fails where wasm-only crates were never downloaded; CI uses it without `--offline`.
