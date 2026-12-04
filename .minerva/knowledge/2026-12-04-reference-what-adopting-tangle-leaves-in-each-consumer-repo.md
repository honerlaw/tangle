# What adopting tangle leaves to do in each consumer repository

**Date**: 2026-12-04
**Type**: reference
**Theme**: adoption
**Summary**: Measured pre-adoption state of seekless, onerlaw-infra and lorestrom under tangle's full catalog, for their adoption units
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (see git history if the worktree has been cleaned up)

## Context
Each tangle phase was proven against a scratch copy of seekless, and phase 4 against
onerlaw-infra. Adoption happens in each repository as a separate unit. This records what tangle
found there, so those units start from the measurement.

The configs are in this unit's `seekless/` folder: `tangle.toml`, `tangle-infra.toml`, and the
mutation harnesses `mutate.py` and `mutate-infra.py`.

## Finding
**seekless** (60b70948c for the ports, a2e8ee25c for the full run):
- Ported configs are clean, and every historical mutation is caught: 18 for import bans, 15 for
  shape rules, 58 for declarative checks, and 19 for infra.
- The full check found 761 findings, all expected before adoption:
  - 333 from tsc. They come from stale `common/dist` and `contract/dist` builds, so CI builds
    dependencies first.
  - 318 `suppression-uncited` directives, to cite or baseline.
  - 110 graph and shape findings.
- Shape allowlists: 10 entries no longer violate and drop out with a fresh baseline. Each remaining
  entry becomes either a cited `[[exemptions]]` entry or a pending baseline entry.
- The copied-code ceiling is re-measured in tangle's tokens: 843 over 6 pairs, where jscpd counted 1031.
- `test_no_committed_secrets.py` is deleted. `no-committed-secrets` excludes it meanwhile.
- infra_lint's standing exemptions are the 8 `[[exemptions]]` in `tangle-infra.toml`.
- `.husky/_/**` is excluded.
- Roots holding only KEDA and Doppler custom resources get no checkov check, by design.
- tangle's ESLint caches live in `node_modules/.cache/tangle/`.

**onerlaw-infra** (b52870c; 7.4 s; 209 raw findings):
- **Config:**
  - checkov `may-evaluate-nothing = ["terraform"]`. No checkov check exists for its DigitalOcean
    cluster resources.
  - kustomize `under = ["k8s"]`. `kit/` is a `__PLACEHOLDER__` template.
  - `vendored = ["k8s/addons"]` for the helm output (140 findings, schema-checked only).
  - hadolint and osv-scanner stay off, since there is no Dockerfile or lockfile.
- **17 citations to fix.** Inline suppressions cite seekless's
  `2026-10-03-decision-cluster-hardening-exemptions.md`, which does not exist there. Three
  `shellcheck disable=SC2016` lack `permanent:`. The repository needs a `records` home.
- **32 findings** are covered by seekless's standing exemptions once those are cited locally.
- **11 real findings:**
  - grafana's two sidecars lack probes (kube-linter ×4, CKV_K8S_8/9 ×2).
  - CiliumNetworkPolicy `grafana-to-kube-api` is never schema-checked until Cilium's CRDs are vendored.
  - SC2310 ×2 at `bootstrap_app_db.sh:37`.
  - A trufflehog hit on a test DSN at `db.example`, to exempt by path.
- checkov had never read any of its four workflows.

**lorestrom** (0cf6261):
- The full check is clean with only `git` on `PATH`.
- copied-code at 50 tokens finds one real copy jscpd misses, in `apps/server/test/e2e.test.ts`
  and `webhooks.test.ts`.

## Implications
- These counts are a starting point. Re-measure at adoption, since each repository has moved on.
- A repository adopting tangle first decides where its records live (`records`), because every
  permanent exemption cites one.

## Related
- [[2026-12-01-decision-permanent-exemptions-cite-a-record-and-must-exempt-something]] — why each suppression needs a local record
- [[2026-12-01-decision-pending-findings-are-held-by-an-exact-ratchet]] — how the pre-adoption findings are held
- [[2026-12-03-bug-checkov-skips-an-unreadable-workflow-silently]] — why onerlaw-infra's workflows were never checked
