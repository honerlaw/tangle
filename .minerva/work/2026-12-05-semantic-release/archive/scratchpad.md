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
- [reviewed — clean] completion verification: Verifier reproduced criteria 1, 3, 4, 5 independently (fresh bare remote, --offline form passes there, tangle 0 findings, 178 tests); criterion 2's CI half and ci.yml's new steps provable only after push (tier: reviewer floor — Verifier). Noted: --verify-tag addition harmless; proposal text says --offline.
- [solo] review triage: 6 FIX / 0 SUGGEST / 0 IGNORE + 1 record fix routed to promote (tier: default-solo row — no finding had two defensible dispositions; for F1 the README reword is dominant inside the unit, changing the repo's squash setting is the user's call and goes to the final report).
- [solo] promote partition: PROMOTE 2 (release-flow decision, default-plugin stub constraint, new theme `releases` shared by both) / MERGE INTO PROPOSAL work notes + review triage / DISCARD gate-process notes / TODO none — the squash-default change is the user's call, surfaced in the final report (tier: default-solo row — no entry had two defensible buckets).
- [reviewed — folded] replan acceptance (GitHub-only hosting, user-directed mid-ship): Skeptic verdict fold — blocking 1 (an interrupted upload left a non-`uploaded` asset that never-replace would wedge; delete non-uploaded assets) and 2 (unordered uploads; npm silently drops a 404ing optional URL dependency; root .tgz last), plus 8 non-blocking (GitHub-like smoke server, checkable criterion 6, stale npm/PyPI texts, environment in criterion 3, pins before assets exist, PEP 440 in set-version, consumer caveats, SHA256SUMS once). All folded (tier: reviewer floor — new-plan acceptance).
- [rechecked — clean] replan fold-audit: all 10 addressed; nits folded (tarballs upload first, SHA256SUMS wording, old-tag dispatch clause, recovery for a failed Qlty assertion, file-name reason).
- CI failure on PR #10 (`test`: checkov exit 127, the cached venv's uv Python missing after the first restore of main's tool cache) fixed in this unit: a venv with a dangling interpreter is State::Missing and gets rebuilt. Pre-existing from phase 4; would have failed every later PR.

- [reviewed — clean] completion verification after the replan: Verifier accepted criteria 1–6 at 480c0c5 (fresh release run, scenarios, smoke, CI green; pnpm URL install also checked). Gaps noted: squash-merge required (branch holds a `fix(external):` commit), bash 5 not exercised for the full upload path (Docker daemon not running; script written to 3.2) (tier: reviewer floor — Verifier).
- [solo] review triage after the replan: 4 FIX (per-tag concurrency on the github job; `--latest=false` unless newest plain tag; recovery docs no longer advise deleting a package asset; bash 3.2 empty-array guard) + 1 verified on GitHub (draft-release probe: custom content types stored verbatim; assets listed by name, not upload order — the "tarballs first helps Qlty" claim removed) (tier: default-solo row — no finding had two defensible dispositions).

## Work notes
- semantic-release 26 needs Node ≥ 26.13; 25.0.9 runs on Node 24 (the npm job's existing Node), so the tooling pins 25.0.9.
- `cargo metadata --locked --offline` fails where wasm-only crates were never downloaded; CI uses it without `--offline`.

## Review triage 2026-12-05
Code review (independent diff reviewer) over main...HEAD; no high-severity findings.
1. FIX — README squash text contradicted COMMIT_OR_PR_TITLE / COMMIT_MESSAGES (single-commit PR lands the commit subject; body footers count). Reworded; recommending the "Pull request title" squash default to the user.
2. FIX — `revert:` without the "This reverts commit" footer released nothing; GitHub's `Revert "…"` was rejected by the gate. Added releaseRules revert → patch (verified: dry run → 0.2.1) and the gate accepts `Revert "…"`.
3. FIX — a partial publish made re-run and dispatch fail (E403 / file exists / release exists). npm loop skips versions already published, PyPI `skip-existing: true`, github job uploads with --clobber when the release exists.
4. FIX — dispatching an older tag would move npm `latest` back; it now publishes under `previous`.
5. FIX — one concurrency group let a push cancel a pending tag dispatch; dispatches get `release-<tag>`, README notes the replaced pending run.
6. FIX — README install line named nonexistent v0.2.0; set to v0.1.0 (set-version.py updates it per release).
7. Record — proposal says `cargo metadata --locked --offline` and release outputs `version`; promote corrects the proposal.
- Absorbed fix: .github/workflows/release.yml — npm `view` exit status alone decided "already published"; it now compares the printed version, so a lookup error cannot skip a publish.

## Review triage 2026-12-05 (after replan)
1. FIX — tag dispatch and main run could upload one tag concurrently (different workflow groups); job-level group `release-assets-<tag>`.
2. VERIFIED — draft-release probe on honerlaw/tangle (deleted, no tag): content types stored verbatim; assets listed by name. Comment/docs claim about upload order corrected.
3. FIX — recovery advice contradicted never-replace for relabelled package assets.
4. FIX — creating an older or pre-release release no longer marks it Latest.
5. FIX — empty `npm_all` under bash 3.2 `set -u`.
