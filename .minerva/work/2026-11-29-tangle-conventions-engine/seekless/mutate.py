"""Two-sided proof for seekless/tangle.toml (the [[checks]] half): the clone passes, each historical
mutation fails with its check's id, and the restored clone passes again.

usage: python3 mutate.py <clone> <tangle binary> [check-id ...]
"""

import json
import pathlib
import re
import subprocess
import sys
import time

clone = pathlib.Path(sys.argv[1])
tangle = sys.argv[2]
only = set(sys.argv[3:])
S = "packages/pipeline/src/seekless_pipeline"


def edit(path, old, new, count=1):
    p = clone / path
    text = p.read_text()
    assert old in text, f"{path}: {old!r} not found"
    p.write_text(text.replace(old, new, count))


def sub(path, pattern, new):
    p = clone / path
    text, n = re.subn(pattern, new, p.read_text(), count=1, flags=re.M)
    assert n, f"{path}: /{pattern}/ not found"
    p.write_text(text)


def append(path, text):
    p = clone / path
    p.parent.mkdir(parents=True, exist_ok=True)
    with p.open("a") as f:
        f.write(text)


def json_edit(path, fn):
    p = clone / path
    data = json.loads(p.read_text())
    fn(data)
    p.write_text(json.dumps(data, indent=2) + "\n")


def rename_everywhere(old, new, under, glob="*.py"):
    for p in (clone / under).rglob(glob):
        t = p.read_text()
        if old in t:
            p.write_text(t.replace(old, new))


MUTATIONS = {
    # ---- fixtures and constants
    "api-crawler-types-fixture": lambda: edit("fixtures/api-crawler-types.json", ', "workday"]', "]"),
    "supported-route-vendors-fixture": lambda: edit("fixtures/supported-route-vendors.json", '"paradox", ', ""),
    "oracle-is-not-an-api-crawler": lambda: edit("fixtures/api-crawler-types.json", '"amazon", ', '"amazon", "oracle_hcm", '),
    "cluster-pod-cidr": lambda: edit("config.json", '"clusterPodCidr": "172.20.0.0/16"', '"clusterPodCidr": "172.21.0.0/16"'),
    "industry-mapping-covers-the-vocabulary": lambda: edit(
        f"{S}/crawl/enrichment/jev/industry_vocabulary.py",
        "JEV_INDUSTRY_VOCABULARY: tuple[str, ...] = (\n",
        'JEV_INDUSTRY_VOCABULARY: tuple[str, ...] = (\n    "orbital_salvage",\n',
    ),
    "fleet-pace-max-boxes": lambda: edit("infra/k8s/crawl-deploy/box/box.yaml", "maxReplicaCount: 60", "maxReplicaCount: 61"),
    "index-versions-are-pinned": lambda: json_edit(
        "config.json", lambda d: d["indexing"]["versions"].update(v12=d["indexing"]["versions"]["v11"])
    ),
    "index-v11-chunking": lambda: edit("config.json", '"maxChunkChars": 8000', '"maxChunkChars": 6000'),
    "description-preview-width": lambda: edit(f"{S}/index/build_embedding_input.py", "DESCRIPTION_PREVIEW_CHARS = 1500", "DESCRIPTION_PREVIEW_CHARS = 1400"),
    "posting-reader-probes": lambda: edit("infra/k8s/crawl-deploy/posting-reader/posting-reader.yaml", "path: /livez", "path: /healthz"),
    "posting-reader-readiness-probe": lambda: edit(
        "infra/k8s/crawl-deploy/posting-reader/posting-reader.yaml", "httpGet: { path: /healthz, port: http }", "httpGet: { path: /livez, port: http }"
    ),
    "migrations-are-journaled": lambda: append("packages/database/migrations/9999_orphan.sql", "SELECT 1;\n"),
    "migrations-are-journaled#twice": lambda: json_edit(
        "packages/database/migrations/meta/_journal.json", lambda d: d["entries"].append(d["entries"][-1])
    ),
    "replay-holds-every-pipeline-secret": lambda: edit("packages/api/src/eval/record/replay/replay-constants.ts", '  "DATABASE_POOL_URL",\n', "", 1),
    # ---- code patterns
    "crawl-clients-take-the-tiered-proxy": lambda: edit(
        f"{S}/crawl/crawlers/greenhouse/crawler.py",
        "make_crawl_http_client(timeout=30)",
        "make_crawl_http_client(timeout=30, proxy=get_proxy_httpx_url())",
    ),
    "no-direct-residential-proxy": lambda: append(
        f"{S}/crawl/crawlers/greenhouse/crawler.py",
        "\n\ndef _fetch(url):\n    return httpx.get(url, timeout=5, proxy=get_proxy_httpx_url())\n",
    ),
    "crawl-client-factory-is-used": lambda: rename_everywhere("make_crawl_http_client", "make_http_client", S),
    "log-calls-do-not-pass-host": lambda: append(f"{S}/shared/classify_page.py", '\n\nlogger.info("host_truncated", host=host)\n'),
}

MUTATIONS.update({
    "prompt-modules-fence-third-party-text": lambda: (
        edit(f"{S}/shared/classify_page.py", "from seekless_pipeline.shared.untrusted.wrap_untrusted_block import wrap_untrusted_block\n", ""),
        edit(f"{S}/shared/classify_page.py", "{wrap_untrusted_block(cleaned)}", "{cleaned}"),
    ),
    "prompt-modules-state-the-untrusted-rule": lambda: (
        edit(f"{S}/shared/classify_page.py", "from seekless_pipeline.shared.untrusted.untrusted_markers import UNTRUSTED_DATA_RULE\n", ""),
        edit(f"{S}/shared/classify_page.py", 'f"{UNTRUSTED_DATA_RULE}\\n\\n"', '"\\n\\n"'),
    ),
    # ---- repository-wide scans
    # The token shape is assembled at runtime, so this file holds no token-like string itself.
    "no-committed-secrets": lambda: append(".env.example", "GHCR_PAT=" + "ghp" + "_A1b2C3d4E5f6G7h8I9j0" + "K1l2M3n4O5p6Q7r8\n"),
    "scripts-need-no-env-file": lambda: edit("packages/api/package.json", "tsx watch --env-file-if-exists", "tsx watch --env-file"),
    "env-file-scan-reaches-the-workspaces": lambda: (clone / "packages/database/package.json").unlink(),
    "no-cluster-in-seekless-terraform": lambda: append("infra/terraform/main.tf", '\nresource "digitalocean_kubernetes_cluster" "x" {}\n'),
    # ---- the TypeScript split
    "workspaces-compile-with-ts7": lambda: json_edit(
        "package-lock.json", lambda d: d["packages"]["packages/frontend/node_modules/typescript"].update(version="6.0.3")
    ),
    "ts7-workspaces-are-the-pinned-ones": lambda: json_edit(
        "package-lock.json", lambda d: d["packages"].pop("packages/frontend/node_modules/typescript")
    ),
    "root-keeps-ts6": lambda: json_edit("package-lock.json", lambda d: d["packages"]["node_modules/typescript"].update(version="7.0.2")),
    "parser-alias-is-ts6": lambda: json_edit("package-lock.json", lambda d: d["packages"]["node_modules/typescript-api"].update(version="6.0.2")),
    "linux-compilers-are-locked": lambda: json_edit(
        "package-lock.json", lambda d: d["packages"]["node_modules/@typescript/typescript-linux-arm64"].update(version="7.0.1")
    ),
    "nothing-imports-ts7-only-export": lambda: append("packages/api/src/planted.ts", 'import ts from "typescript";\nexport const v = ts.version;\n'),
    "parser-importers-are-seen": lambda: [
        rename_everywhere('"typescript-api"', '"typescript-parser"', "packages", g)
        for g in ("*.ts", "*.tsx", "*.mts", "*.js", "*.mjs")
    ],
    # ---- images and pins
    "opensearch-mcp-version": lambda: edit("infra/opensearch-mcp/requirements.txt", "opensearch-mcp-server-py==0.12.0", "opensearch-mcp-server-py==0.13.0"),
    "opensearch-mcp-revision": lambda: edit("infra/opensearch-mcp/Dockerfile", "ARG IMAGE_REVISION=3", "ARG IMAGE_REVISION=0"),
    "opensearch-mcp-reads-the-vendored-spec": lambda: edit("infra/opensearch-mcp/serve.py", "tool_generator.fetch_github_spec = _read_vendored_spec\n", ""),
    "opensearch-mcp-drops-credential-headers": lambda: edit(
        "infra/opensearch-mcp/serve.py",
        'TOOL_REGISTRY["GenericOpenSearchApiTool"]["function"] = _generic_api_without_credential_headers\n',
        "",
    ),
    "opensearch-mcp-content-headers": lambda: edit(
        "infra/opensearch-mcp/serve.py",
        'CONTENT_HEADERS = {"accept", "content-type"}',
        'CONTENT_HEADERS = {"accept", "content-type", "authorization"}',
    ),
    "playwright-images-are-digest-pinned": lambda: sub(".github/workflows/visual.yml", r"(playwright:v1\.64\.1-noble)@sha256:[0-9a-f]{64}", r"\1"),
    "playwright-image-is-the-locked-version": lambda: edit(".github/workflows/visual.yml", "playwright:v1.64.1-noble@", "playwright:v1.63.0-noble@"),
    "deploy-placeholder-only-in-images": lambda: append("infra/k8s/crawl-deploy/indexer/indexer.yaml", "  seekless.ai/tag: PINNED-BY-CI\n"),
    # ---- observability
    "dashboards-configmap-is-the-directory": lambda: edit("infra/k8s/grafana-app/kustomization.yaml", "      - dashboards/seekless-egress.json\n", ""),
    "dashboard-uids-are-their-file-names": lambda: edit(
        "infra/k8s/grafana-app/dashboards/seekless-egress.json", '  "uid": "seekless-egress"', '  "uid": "seekless-egress-2"'
    ),
    "dashboard-uids-are-valid": lambda: edit(
        "infra/k8s/grafana-app/dashboards/seekless-egress.json", '  "uid": "seekless-egress"', '  "uid": "seekless egress!"'
    ),
    "dashboards-carry-no-id": lambda: edit(
        "infra/k8s/grafana-app/dashboards/seekless-egress.json", '  "uid": "seekless-egress"', '  "id": 7,\n  "uid": "seekless-egress"'
    ),
    # ---- the egress proxy
    "squid-denies-private-ranges": lambda: edit("infra/k8s/crawl/box-squid.conf", "acl to_private dst 169.254.0.0/16\n", ""),
    "squid-denies-private-v6-ranges": lambda: edit("infra/k8s/crawl/box-squid.conf", "acl to_private_v6 dst fe80::/10\n", ""),
    "squid-access-order": lambda: (
        edit("infra/k8s/crawl/box-squid.conf", "http_access allow box\n", ""),
        edit("infra/k8s/crawl/box-squid.conf", "http_access deny to_private\n", "http_access allow box\nhttp_access deny to_private\n"),
    ),
    "squid-admits-only-loopback": lambda: edit(
        "infra/k8s/crawl/box-squid.conf", "acl box src 127.0.0.1/32 ::1/128", "acl box src 127.0.0.1/32 ::1/128 10.0.0.0/8"
    ),
    # ---- CI workflows
    "check-is-a-list-of-parts": lambda: json_edit("package.json", lambda d: d["scripts"].update(check=d["scripts"]["check"] + " && echo done")),
    "check-parts-exist": lambda: json_edit("package.json", lambda d: d["scripts"].update(check=d["scripts"]["check"] + " && npm run check:new")),
    "actions-are-pinned-to-a-sha": lambda: edit(
        ".github/workflows/infra-lint-online.yml",
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1",
        "actions/checkout@v7 # v7.0.1",
    ),
    "pinned-actions-name-their-tag": lambda: edit(
        ".github/workflows/infra-lint-online.yml",
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1",
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    ),
    "compose-publishes-on-loopback": lambda: edit("docker/docker-compose.yml", '"127.0.0.1:5432:5432"', '"5432:5432"'),
    "eas-builds-only-on-push": lambda: edit(
        "packages/frontend/.eas/workflows/testflight.yml", "  push:\n    tags:", "  push:\n    branches: [main]\n    tags:"
    ),
    "eas-builds-only-on-the-release-tag": lambda: edit("scripts/release-ios.sh", 'TAG="ios"', 'TAG="ios-release"'),
    "image-builds-are-plain": lambda: edit(".github/actions/publish-docr-image/action.yml", "provenance: false", "provenance: true"),
    "ci-images-name-a-registry": lambda: edit(
        ".github/workflows/ci.yml", "image: mirror.gcr.io/opensearchproject/opensearch", "image: opensearchproject/opensearch"
    ),
    "ci-images-skip-docker-hub": lambda: edit(
        ".github/workflows/ci.yml", "image: mirror.gcr.io/opensearchproject/opensearch", "image: docker.io/opensearchproject/opensearch"
    ),
    "ci-service-images-keep-their-digest": lambda: sub(".github/workflows/ci.yml", r"(opensearch:2\.19\.0)@sha256:[0-9a-f]{64}", r"\1"),
})


def run():
    t = time.time()
    out = subprocess.run(
        [tangle, "check", ".", "--only", "declarative", "--no-baseline"],
        cwd=clone,
        capture_output=True,
        text=True,
    )
    return out.returncode, out.stdout + out.stderr, time.time() - t


def restore():
    subprocess.run(["git", "checkout", "-q", "--", "."], cwd=clone, check=True)
    subprocess.run(["git", "clean", "-fdq", "-e", "tangle.toml"], cwd=clone, check=True)


restore()
code, text, took = run()
assert code == 0, f"the clone must pass first:\n{text}"
print(f"clean: pass in {took:.2f}s")
failed = 0
for name, mutate in MUTATIONS.items():
    check = name.split("#")[0]
    if only and check not in only:
        continue
    mutate()
    code, text, _ = run()
    caught = code == 1 and f"{check}" in text
    print(f"{'caught' if caught else 'MISSED'}  {name}")
    if not caught:
        failed += 1
        print("    " + "\n    ".join(text.strip().splitlines()[-6:]))
    restore()
code, text, took = run()
assert code == 0, f"the restored clone must pass:\n{text}"
print(f"restored: pass in {took:.2f}s; {failed} missed")
sys.exit(1 if failed else 0)
