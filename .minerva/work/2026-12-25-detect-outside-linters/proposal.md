# Proposal: detect-outside-linters

**Date**: 2026-12-25
**Status**: Shipped (2026-12-25)

## Goal
`tangle check` runs every outside linter whose input files it finds, with no `[external.<tool>]` section, as it has done for the
language linters since 3.0. Where a tool needs a fact only the repository knows, tangle says so in a finding instead of staying silent.

## Why
A repository with workflows, Dockerfiles, scripts, Terraform or lockfiles and no `[external]` section gets no lint of them and no word
that they went unlinted. The file predicates, pinned downloads and coverage rule exist already; only the switch is manual.

## Approach
1. **Detection.** `crates/tangle-external/src/detect.rs` also detects outside tools, adding an empty table when the section is absent:
   actionlint (workflows), zizmor (workflows, actions), shellcheck (shell scripts, or a composite action with a shell step), hadolint
   (Dockerfiles), tflint (`.tf`), checkov (`.tf`, Dockerfiles, workflows, or a kustomization when kustomize runs), osv-scanner (the lockfile
   names it reads), trufflehog (any file), kustomize (a kustomization file), kube-linter (when kustomize runs). Predicates are shared with the
   planners, not copied. Detection only adds: an explicit section with nothing to lint stays the run error it is today.
2. **Predicates tightened**, for detected and configured tools alike, because they were written for opt-in use:
   `Dockerfile*.dockerignore`, prose (`Dockerfile.md`) and `DockerfileParser.java` are not Dockerfiles; an `action.yml` is an action only when it has a top-level `runs` key (parsed; read by line when it does not parse); checkov's
   `github_actions` is chosen by the workflow predicate, not by any file under `.github/workflows`.
3. **Input a tool legitimately has nothing to say about is clean**, for detected and configured tools alike unless stated:
   - osv-scanner exit 128 with "No package sources found" (a lockfile with no packages). A malformed lockfile and no network both exit 127.
   - checkov kubernetes expects a result only from a render holding a kind checkov 3.3.29 has checks for (a positive list measured from its
     source: workloads, Service, Ingress, ConfigMap, Secret, ServiceAccount, RBAC kinds, PodSecurityPolicy). This replaces
     `has_builtin_object`, so a Namespace-only, CRD-only or custom-resource-only root is clean. Nothing expected means "evaluated nothing" is
     not an error. All-vendored roots: the framework is not run.
   - kube-linter: an empty render, or only vendored roots, is no error.
   - checkov terraform that evaluates nothing: tolerated only when checkov is detected (injected `may-evaluate-nothing = ["terraform"]`;
     Terraform parse errors are still caught). An explicit section keeps today's strictness.
4. **A detected tool that could not evaluate its input reports it and the run goes on.** For a tool with no section of its own, an input the
   planner cannot read (an unparseable action.yml), or any failure a job's parser raises (no report, an undocumented exit code, "evaluated nothing",
   an input the report leaves out), becomes ONE `<tool>/not-evaluated` finding per tool, on the first file detected for the tool, listing each failure
   with its error and the files handed over (the first few, then a count). The planner skips an input it cannot read and plans the rest; results of
   the tool's other jobs are kept. Fingerprint: the tool alone. It names the ways out: fix or `exclude` the file, or cite the tool off. A detected tool
   that plans no job is clean. With a section of its own, all of these stay run errors. Failures about the machine carry a typed marker and stay
   run errors even when detected: a tool that cannot be fetched, verified or started (checkov without `uv`), and osv-scanner failing to reach osv.dev
   (exit 127 whose stderr names `vulnmatch/osvdev`; any other 127, such as a malformed lockfile, is an input failure).
5. **Kustomize that cannot build (user's decision).** When kustomize is detected, each kustomization that cannot be parsed, and each root that
   cannot be built or whose render or CRDs cannot be parsed, is one `kustomize/build` finding on that file with kustomize's error, naming `under`
   and `exclude`, and saying that an exemption or a cited `enabled = false` leaves the Kubernetes linters off. For that run kube-linter, kubeconform, checkov's kubernetes framework and the
   orphan-manifest check are skipped, since a partial render gives false findings; the finding says so. checkov's other frameworks and all other
   linters run. The finding is reported whenever something selected needed the render, whatever `--only` names. With an explicit
   `[external.kustomize]` it stays a run error.

   **Checks that did not run are not judged.** A `not-evaluated` or `kustomize/build` finding carries the rule-id prefixes it left unchecked: the
   tool's family, or `kube-linter/`, `kubeconform/`, `checkov/CKV_K8S_`, `checkov/CKV2_K8S_` and `external-coverage`. They are collected before
   exemptions are applied. Under such a prefix an exemption that matched nothing is not unused, and a baseline entry is neither stale, lowered nor held
   to a ceiling. `tangle baseline` keeps the existing entries (the larger wins for a shared key, so new debt can be accepted while a failure is exempted) and refuses to write (exit 2) while an unexempted
   finding of either kind exists. `--lower` leaves those entries alone and reports the finding. (All of `external-coverage` goes unjudged, because its
   findings share one rule id.) When the finding is exempted, the summary line says what was not fully checked.
6. **Missing facts.** kubeconform needs `kubernetes-version`, squawk needs `assume-in-transaction`; neither is guessed. When its input exists
   (kustomize runs; an .sql file matches squawk's default glob `**/migrations/**/*.sql`) and the tool has neither a section nor a cited switch,
   `external-coverage` reports ONE finding per tool, on the first such file, naming the key to set or how to cite the tool off (squawk: "if these
   are not Postgres migrations"). Fingerprint keyed on the tool. It fires even when no tool at all is enabled.
7. **external-coverage** no longer waits for an [external] section. In practice that adds the missing-fact findings and the orphan-manifest check;
   the per-file branches remain for a tool narrowed (checkov `frameworks`) or uncovered. A cited `[external.kustomize] enabled = false`
   accounts for kustomizations, and then kube-linter, kubeconform and checkov-kubernetes are neither detected nor asked for.
8. **Unchanged:** pins, hashes, strictness, exemptions, `--only` semantics for Qlty's embed, cited `enabled = false` as the only off-switch.
   `tangle tools fetch|verify` with no names cover what is detected.
9. **tangle adopts it:** remove the redundant empty sections (actionlint, zizmor, shellcheck, osv-scanner, trufflehog) from tangle.toml; fix or
   cite what checkov newly reports.
10. **Tests:** fixtures running bare `check`/`baseline`/`tools verify`, or `--only external-coverage` beside a kustomization, name their tools or cite
   off what they do not test. tests/tools.rs, owned.rs, detect.rs, cognitive.rs, shape_and_exemptions.rs, declarative.rs, cli.rs and detect.rs's
   unit tests are in scope. Tests of old behaviour (outside files not judged without a section) are rewritten.
11. **Docs** per the repo's docs-sync skill: README and docs/src (detection table, required facts, not-evaluated and build findings, tools
   fetch/verify, "Upgrading to 4.0": new findings, downloads, `uv`, the network, what osv-scanner sends to osv.dev, trufflehog everywhere,
   how to switch each off).
12. **Record:** a decision entry amending, by link: the squawk entry ("SQL files are not a coverage category"), the checkov unreadable-workflow entry
   (a rendered root is expected in the report when it holds a kind checkov has checks for, not any built-in object), and the outside-tools
   entry's trust checks (a run error for configured tools, a finding for detected ones). Module docs in lib.rs and outside.rs change with the code.
13. One PR titled `feat!:`; semantic-release cuts 4.0.0 to GitHub, npm and PyPI. The PR body and final report state the osv.dev disclosure.

## Success criteria
- [x] With no tangle.toml, a fixture with a bad workflow, composite action, script, Dockerfile, .tf, lockfile, token and kustomization gets a finding
      from each of actionlint, zizmor, shellcheck, hadolint, tflint, checkov, kube-linter, osv-scanner and trufflehog (TANGLE_FETCH_TESTS=1, in CI).
- [x] That fixture gets exactly one external-coverage finding for kubeconform and, with a migration, one for squawk; each goes away when the
      section supplies the fact or cites the tool off. The squawk one appears even when nothing else is enabled.
- [x] Unit tests: each tool is detected only when its input exists; a cited switch removes it (kustomize's also removes its consumers); an explicit
      section is left as written.
- [x] No run error, and no finding about being unable to evaluate, from: a dependency-free npm lock, variables-only Terraform, kustomize roots
      holding only a custom resource / only a CRD / only a Namespace / nothing, `Dockerfile.dockerignore`, and a non-Actions `config/action.yml`.
- [x] A detected tool whose job fails yields one `<tool>/not-evaluated` finding while other linters' findings are still reported; the same input under an
      explicit section exits 2.
- [x] A detected kustomization that cannot be built is one `kustomize/build` finding, also under `--only kube-linter`; no Kubernetes linter finding or orphan
      finding appears; other linters' findings do; an explicit `[external.kustomize]` exits 2.
- [x] `check --only graph,unused,shape,declarative` fetches and runs nothing external.
- [x] Without TANGLE_FETCH_TESTS, no test except `tangle_checks_itself_clean` fetches an outside tool; that one runs this repository's own gate, fetches
      them today, and additionally needs checkov, hence uv, which CI installs.
- [x] tangle.toml has no empty [external.<tool>] section and `tangle check .` on this repository exits 0.
- [x] README and docs/src describe the detection and carry "Upgrading to 4.0".
- [x] With an unbuildable detected kustomization, existing kube-linter and CKV_K8S exemptions and baseline entries give no unused or stale finding; `baseline --lower`
      leaves the entries; plain `baseline` exits 2 and leaves the file unchanged; a CKV_DOCKER exemption that matches nothing is still reported unused.
- [x] A detected shellcheck beside an action.yml that has `runs:` and does not parse gives one `shellcheck/not-evaluated` finding,
      not exit 2, and the scripts elsewhere are still linted.
- [x] Unit tests: osv-scanner's no-network stderr is a run error when detected; its malformed-lockfile stderr is a `not-evaluated` finding.

## Open Questions
None.
