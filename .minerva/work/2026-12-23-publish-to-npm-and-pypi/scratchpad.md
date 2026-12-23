# Scratchpad: publish-to-npm-and-pypi

> **Ephemeral working memory.** Most of what lands here is noise — small
> decisions that don't matter, dead ends, momentary confusion. At feature
> completion, run `minerva:promote`: significant items get promoted to
> `.minerva/knowledge/`, `proposal.md` gets updated to match reality, and
> the raw scratchpad is archived.

- 2026-12-23: all five npm names and `onerlaw-tangle` on PyPI answered 404 (free). `npm whoami` fails on this machine: the user must `npm login` before the bootstrap; whether that login owns `@onerlaw` is unverified until then.
- npm publish logic lives in `scripts/publish-npm.sh`, shared by release.yml, the bootstrap and the smoke, so CI exercises the real publish path against a stand-in registry (incl. one that lags behind a publish: the "cannot publish over" 403 counts as already published).
- Gotchas in that script: npm prompts for 2FA only when stdout is a TTY, so only stderr may be piped; `npm view` failures other than E404 must stop the run; macOS bash 3.2 cannot `wait` for a process substitution, so stderr goes through a real pipe.
- `gh … | grep -q` under pipefail fails when grep closes the pipe early (hit in the bootstrap).
- `release-assets.sh` checked against a stand-in `gh`: first run 5 uploads, re-run with rebuilt tarballs 0 uploads and unchanged SHA256SUMS.
- docs-site (`docs/src/install.md`) still says "no npm or PyPI": check at ship time which unit merges first.
- Rollout still to do after review: `release` environment (main only), bootstrap `--publish`, PyPI pending publisher, merge within 2 days.

## Review triage 2026-12-23
- [FIXED] #1 med  bootstrap-npm.sh:60 — a failed `npm trust list` read as "no publisher"; now registers all, reports failures, lists the result
- [FIXED] #2 low  scripts/publish-npm.sh:35 — `sort -V` puts x-rc.1 above x; a pre-release `latest` is always replaced
- [FIXED] #3 low  scripts/package-smoke.sh — CI now covers `latest`, `previous`, a failing registry and a relative directory
- [FIXED] #4 low  .github/workflows/ci.yml:51 — stale comment
- [FIXED] #5 low  bootstrap-npm.sh:29 — misleading "already published from CI"
- [FIXED] #6 low  README.md Constraints — provenance commit on a tag dispatch
