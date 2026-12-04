# checkov skips a workflow it cannot read, silently

**Date**: 2026-12-03
**Type**: bug
**Theme**: external-tools
**Summary**: checkov 3.3.29 runs no check on a workflow whose `cancel-in-progress` is an expression and reports no parsing error; tangle hands it a readable copy and requires every input to appear in the report
**Context**: .minerva/work/2026-11-29-tangle-conventions-engine (phase 4; see git history if the worktree has been cleaned up)

## Context
tangle's checkov adapter first guarded only against a framework evaluating nothing at all. On
onerlaw-infra every workflow was skipped, which tripped that guard; seekless's 12 workflows produced
899 passed checks, which did not.

## Finding
- A workflow with `cancel-in-progress: ${{ github.event_name == 'pull_request' }}` (valid GitHub
  syntax) gets no check result at all: `parsing_errors` stays 0 and the summary counts nothing for
  it. Changing the scalar to `true` makes the same file evaluate ~100 checks.
- Seekless's `ci.yml` and `infra.yml` carry that line, so infra_lint's checkov never checked them,
  and neither did tangle's first port. A planted `permissions: write-all` in `ci.yml` passed.
- checkov reads workflows only under a `.github/workflows/` directory, and its `quiet` setting drops
  passed checks from the JSON report (so they cannot be used to prove a file was read).

## Implications
- tangle copies each workflow into its scratch `.github/workflows/` with an expression-valued
  `cancel-in-progress` set to `true` on the same line (no checkov check reads it; line numbers hold).
- Every workflow, Dockerfile, and rendered root that holds a built-in Kubernetes object must appear
  in checkov's report (passed, failed or skipped), or the run fails naming it. A root of only
  custom resources (KEDA ScaledJobs, DopplerSecrets) is exempt: checkov has no check for them.
  Terraform is checked per directory: a file without resources legitimately has no result.
- An aggregate "it evaluated something" is not evidence that every input was read. For any outside
  tool, prove coverage per input where its report allows it.

## Related
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — the strictness this hole undercut
