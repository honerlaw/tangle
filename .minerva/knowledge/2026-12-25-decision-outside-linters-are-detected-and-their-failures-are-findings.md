# Outside linters are detected, and what a detected one cannot evaluate is a finding

**Date**: 2026-12-25
**Type**: decision
**Theme**: external-tools
**Summary**: Outside linters run on files they find; a detected tool's input failure is a finding, a configured one's ends the run
**Context**: .minerva/work/2026-12-25-detect-outside-linters (see git history if the worktree has been cleaned up)

## Context
Since 3.0 the language linters are detected, but an outside linter ran only with an
`[external.<tool>]` section. A repository with workflows, Dockerfiles or lockfiles and no section
got no lint of them and no word of it. The outside tools' trust checks ("nothing read is an
error") were written for tools someone had asked for: applied to a detected tool, an ordinary
input such as a lockfile with no dependencies would have ended the whole run.

## Finding
- **All ten are detected**, osv-scanner and trufflehog included: kustomize, kube-linter, actionlint,
  zizmor, shellcheck, hadolint, tflint, checkov, osv-scanner, trufflehog. The user asked for as many
  as possible. The price is stated in the upgrade notes: osv-scanner sends lockfile package names and
  versions to osv.dev, and checkov needs `uv`.
- **A missing fact is asked for, never guessed.** kubeconform (`kubernetes-version`) and squawk
  (`assume-in-transaction`) are not detected; one `external-coverage` finding per tool asks for it.
- **A detected tool's input failure is one `<tool>/not-evaluated` finding** and the run goes on. With
  a section the same failure is a run error. A failure of the machine (`catalog::Unavailable`: not
  fetched, not verified, not started, osv.dev not reachable) ends the run either way.
- **A detected kustomization that does not build is a `kustomize/build` finding**, and the Kubernetes
  linters and the orphan check are skipped for that run (the user's decision): a partial render
  gives false findings about the rest.
- **What did not run is not judged.** `Rule::unjudged` names the rule-id prefixes such a finding
  leaves unchecked. Under them an exemption is not unused and a baseline entry is neither stale nor
  lowered; `tangle baseline` refuses to write until the finding is fixed or exempted.
- **Input with nothing to say is clean** for detected and configured tools: osv-scanner's exit 128,
  and a render of only kinds checkov has no check for (`CHECKOV_KINDS`, measured on 3.3.29).

## Implications
- Predicates now choose what runs in every repository, not only where someone opted in. A loose one
  (`Dockerfile.md`, another tool's `action.yml`) is a false finding for people who configured
  nothing. A strict one silently skips a file: the first `runs:` test missed a byte-order mark.
- A new outside tool needs a predicate shared by detection and its planner, and per-input handling:
  a planner calls `Ctx::unreadable` for a file it cannot read, rather than returning the error,
  which would drop the tool's other jobs.
- Bumping checkov means measuring `CHECKOV_KINDS` again.
- While a failure is exempted, its tool's baseline entries can grow by `tangle baseline` but are never
  called stale, and the summary line says what was not fully checked.

## Related
- [[2026-12-13-decision-squawk-requires-the-migration-runners-transaction-fact]] — amends: `.sql` under `migrations` now asks for the fact; other SQL is still not a coverage category
- [[2026-12-03-bug-checkov-skips-an-unreadable-workflow-silently]] — amends: a rendered root is expected in the report when it holds a kind checkov has checks for
- [[2026-12-03-decision-outside-tools-are-pinned-by-tangle-and-strict-by-tangle]] — amends: pins and strictness stand; the trust checks end the run only for a configured tool
- [[2026-12-14-decision-an-embedding-host-runs-tangle-without-its-language-linters]] — why Qlty's plugin still runs none of these
