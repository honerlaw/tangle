"""Two-sided proof for seekless's infra_lint gates through tangle's outside linters: the clone
passes, each planted violation fails with the expected rule id, and the restored clone passes.

usage: python3 mutate-infra.py <clone> <tangle binary> <infra tangle.toml> [name ...]

The clone's infra findings are held to the same exemptions infra_lint's runners carried; the
husky hook scripts (extensionless shell scripts infra_lint never linted) are excluded here and
left for the adoption unit.
"""

import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

clone = pathlib.Path(sys.argv[1])
tangle = sys.argv[2]
base_config = pathlib.Path(sys.argv[3]).read_text()
only = set(sys.argv[4:])
config = pathlib.Path(tempfile.mkdtemp()) / "tangle.toml"


def edit(path, old, new):
    p = clone / path
    text = p.read_text()
    assert old in text, f"{path}: {old!r} not found"
    p.write_text(text.replace(old, new, 1))


def sub(path, pattern, new):
    p = clone / path
    text, n = re.subn(pattern, new, p.read_text(), count=1, flags=re.M)
    assert n, f"{path}: /{pattern}/ not found"
    p.write_text(text)


def write(path, text):
    p = clone / path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text)


def append(path, text):
    with (clone / path).open("a") as f:
        f.write(text)


WORKFLOW = """name: planted
on: workflow_dispatch
permissions: {}
jobs:
  x:
    name: x
    runs-on: ubuntu-latest
    timeout-minutes: 5
    steps:
      - name: s
        run: echo "${HOME}"
"""

# name -> (rule id the run must report, mutation)
MUTATIONS = {
    "actionlint-runner-label": ("actionlint/runner-label", lambda: edit(".github/workflows/ci.yml", "runs-on: ubuntu-latest", "runs-on: ubuntu-lates")),
    "actionlint-shellcheck-in-run": ("actionlint/SC2086", lambda: write(".github/workflows/planted.yml", WORKFLOW.replace('echo "${HOME}"', "echo $HOME"))),
    "zizmor-unpinned-uses": ("zizmor/unpinned-uses", lambda: write(
        ".github/workflows/planted.yml", WORKFLOW.replace("      - name: s\n        run: echo \"${HOME}\"\n", "      - name: s\n        uses: actions/checkout@v4\n        with:\n          persist-credentials: false\n"))),
    "checkov-gha-write-all": ("checkov/CKV2_GHA_1", lambda: write(".github/workflows/planted.yml", WORKFLOW.replace("permissions: {}", "permissions: write-all"))),
    # ci.yml's expression-valued cancel-in-progress made checkov 3.3.29 skip the whole file
    # (infra_lint never checked it); tangle hands checkov a readable copy.
    "checkov-gha-in-ci-yml": ("checkov/CKV2_GHA_1", lambda: edit(".github/workflows/ci.yml", "permissions:\n  contents: read\n", "permissions: write-all\n")),
    "shellcheck-script": ("shellcheck/SC2086", lambda: append(".github/scripts/is-descendant.sh", "\nrm -rf $1/tmp\n")),
    "shellcheck-composite-step": ("shellcheck/SC2086", lambda: sub(
        ".github/actions/free-runner-disk/action.yml", r"(      run: \|\n)(        )", r"\1\2echo $UNQUOTED_PLANT\n\2")),
    "suppression-uncited": ("suppression-uncited", lambda: append(".github/scripts/is-descendant.sh", "\n# shellcheck disable=SC2034\nunused_plant=1\n")),
    "hadolint-unpinned-apt": ("hadolint/DL3008", lambda: append("infra/mcp-gateway/containers/bing/Dockerfile", "\nRUN apt-get update && apt-get install -y curl\n")),
    "checkov-dockerfile-healthcheck": ("checkov/CKV_DOCKER_2", lambda: sub("infra/mcp-gateway/containers/bing/Dockerfile", r"^# checkov:skip=CKV_DOCKER_2:.*\n", "")),
    "tflint-untyped-variable": ("tflint/terraform_typed_variables", lambda: append("infra/terraform/variables.tf", '\nvariable "planted" {}\n')),
    "checkov-terraform-droplet": ("checkov/CKV_DIO_", lambda: append(
        "infra/terraform/main.tf", '\nresource "digitalocean_droplet" "planted" {\n  image  = "ubuntu-24-04-x64"\n  name   = "planted"\n  region = "nyc1"\n  size   = "s-1vcpu-1gb"\n}\n')),
    "kube-linter-latest-tag": ("kube-linter/latest-tag", lambda: edit("infra/k8s/crawl-deploy/indexer/indexer.yaml", "seekless-pipeline:PINNED-BY-CI", "seekless-pipeline:latest")),
    "checkov-k8s-privilege-escalation": ("checkov/CKV_K8S_20", lambda: edit("infra/k8s/crawl-deploy/indexer/indexer.yaml", "allowPrivilegeEscalation: false", "allowPrivilegeEscalation: true")),
    "kubeconform-core-schema": ("kubeconform/invalid", lambda: edit("infra/k8s/crawl-deploy/indexer/indexer.yaml", "runAsNonRoot: true", "runAsNonRoot: true\n        runAsNobody: true")),
    "kubeconform-crd-schema": ("kubeconform/invalid", lambda: edit("infra/k8s/crawl-deploy/box/box.yaml", "spec:\n  pollingInterval: 120", "spec:\n  plantedKey: 1\n  pollingInterval: 120")),
    "kustomize-orphan-manifest": ("external-coverage", lambda: write(
        "infra/k8s/crawl/planted.yaml", "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: planted\n  namespace: crawl\ndata: {}\n")),
}

# Config mutations: the run must stop with a run error naming the problem.
CONFIG_MUTATIONS = {
    "kubectl-kustomize-parity": ('kubectl = "v1.35.0"', "applies with kustomize 5.7.1"),
    "kustomize-root-floor": ("min-roots = 99", "below `min-roots = 99`"),
}


def run(cfg=base_config):
    config.write_text(cfg)
    t = time.time()
    out = subprocess.run(
        [tangle, "check", ".", "--only", "external", "--no-baseline", "--config", str(config)],
        cwd=clone, capture_output=True, text=True,
    )
    return out.returncode, out.stdout + out.stderr, time.time() - t


def restore():
    subprocess.run(["git", "checkout", "-q", "--", "."], cwd=clone, check=True)
    subprocess.run(["git", "clean", "-fdq", "-e", "tangle.toml"], cwd=clone, check=True)


restore()
code, text, took = run()
assert code == 0, f"the clone must pass first:\n{text[-3000:]}"
print(f"clean: pass in {took:.1f}s")
failed = 0
for name, (rule, mutate) in MUTATIONS.items():
    if only and name not in only:
        continue
    mutate()
    code, text, _ = run()
    caught = code == 1 and rule in text
    print(f"{'caught' if caught else 'MISSED'}  {name} ({rule})")
    if not caught:
        failed += 1
        print("    " + "\n    ".join(text.strip().splitlines()[-8:]))
    restore()
for name, (line, message) in CONFIG_MUTATIONS.items():
    if only and name not in only:
        continue
    key = line.split(" = ")[0]
    cfg = re.sub(rf"^{re.escape(key)} = .*$", line, base_config, count=1, flags=re.M)
    assert cfg != base_config, name
    code, text, _ = run(cfg)
    caught = code == 2 and message in text
    print(f"{'caught' if caught else 'MISSED'}  {name} (run error)")
    if not caught:
        failed += 1
        print("    " + "\n    ".join(text.strip().splitlines()[-4:]))
code, text, took = run()
assert code == 0, f"the restored clone must pass:\n{text[-3000:]}"
print(f"restored: pass in {took:.1f}s; {failed} missed")
shutil.rmtree(config.parent)
sys.exit(1 if failed else 0)
