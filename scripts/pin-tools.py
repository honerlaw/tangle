#!/usr/bin/env python3
"""Regenerate crates/tangle-external/catalog/catalog.toml: every outside tool's pinned version,
and for each platform, the artifacts tangle may fetch it from with their sha256s.

    python3 scripts/pin-tools.py            # rewrite the catalog
    python3 scripts/pin-tools.py --check    # exit 1 if the committed catalog is stale

For each artifact it downloads the file, hashes it, and extracts the tool's binary to hash that
too (tangle verifies the cached binary on every run). Where upstream publishes a checksum file,
the download must match it; where it does not, the catalog's hash is tangle's own measurement.
An npm tarball must match the sha512 the registry publishes.
Go fallbacks record the module's `h1:` sum from sum.golang.org. checkov's hash-locked
requirements are compiled with `uv pip compile --generate-hashes`.

A tool bump is: change its version below, run this, run `cargo test`, release tangle.
Maintainers only: tangle's users never need Python.
"""

import base64
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "crates/tangle-external/catalog"
PLATFORMS = ("macos-aarch64", "macos-x86_64", "linux-x86_64", "linux-aarch64")

GH = "https://github.com"

# platform -> (os word, arch word) for each upstream naming scheme.
GO_NAMES = {p: ({"macos": "darwin"}.get(p.split("-")[0], "linux"), {"aarch64": "arm64", "x86_64": "amd64"}[p.split("-")[1]]) for p in PLATFORMS}
TRIPLES = {
    "macos-aarch64": "aarch64-apple-darwin",
    "macos-x86_64": "x86_64-apple-darwin",
    "linux-x86_64": "x86_64-unknown-linux-gnu",
    "linux-aarch64": "aarch64-unknown-linux-gnu",
}

# cargo-dist triples (Ruff, ty): the Linux builds are the static musl ones, like tangle's own.
DIST_TRIPLES = {
    "macos-aarch64": "aarch64-apple-darwin",
    "macos-x86_64": "x86_64-apple-darwin",
    "linux-x86_64": "x86_64-unknown-linux-musl",
    "linux-aarch64": "aarch64-unknown-linux-musl",
}

BIOME_NAMES = {
    "macos-aarch64": "darwin-arm64",
    "macos-x86_64": "darwin-x64",
    "linux-x86_64": "linux-x64-musl",
    "linux-aarch64": "linux-arm64-musl",
}

BIOME_TAG = "%40biomejs%2Fbiome%40"

# tsgolint's npm packages, one per platform; each binary is static.
TSGOLINT_NAMES = {
    "macos-aarch64": "darwin-arm64",
    "macos-x86_64": "darwin-x64",
    "linux-x86_64": "linux-x64",
    "linux-aarch64": "linux-arm64",
}

SQUAWK_NAMES = {
    "macos-aarch64": "darwin-arm64",
    "macos-x86_64": "darwin-x64",
    "linux-x86_64": "linux-musl-x64",
    "linux-aarch64": "linux-musl-arm64",
}

TOOLS: dict[str, dict[str, Any]] = {
    "actionlint": {
        "version": "1.7.12",
        "release": lambda v, p: f"{GH}/rhysd/actionlint/releases/download/v{v}/actionlint_{v}_{GO_NAMES[p][0]}_{GO_NAMES[p][1]}.tar.gz",
        "checksums": lambda v: f"{GH}/rhysd/actionlint/releases/download/v{v}/actionlint_{v}_checksums.txt",
        "go": ("github.com/rhysd/actionlint", "github.com/rhysd/actionlint/cmd/actionlint"),
    },
    "zizmor": {
        "version": "1.31.0",
        "release": lambda v, p: f"{GH}/zizmorcore/zizmor/releases/download/v{v}/zizmor-{TRIPLES[p]}.tar.gz",
        "pypi": ("zizmor", "1.31.0"),
    },
    "shellcheck": {
        "version": "0.11.0",
        "release": lambda v, p: f"{GH}/koalaman/shellcheck/releases/download/v{v}/shellcheck-v{v}.{GO_NAMES[p][0]}.{p.split('-')[1]}.tar.gz",
        "pypi": ("shellcheck-py", "0.11.0.1"),
    },
    "hadolint": {
        "version": "2.15.1",
        "release": lambda v, p: f"{GH}/hadolint/hadolint/releases/download/v{v}/hadolint-{p.split('-')[0]}-{GO_NAMES[p][1] if p.endswith('aarch64') else 'x86_64'}",
        "checksums": lambda v: f"{GH}/hadolint/hadolint/releases/download/v{v}/checksums.sha256",
        "pypi": ("hadolint-bin", "2.15.1"),
    },
    "tflint": {
        "version": "0.64.0",
        "release": lambda v, p: f"{GH}/terraform-linters/tflint/releases/download/v{v}/tflint_{GO_NAMES[p][0]}_{GO_NAMES[p][1]}.zip",
        "checksums": lambda v: f"{GH}/terraform-linters/tflint/releases/download/v{v}/checksums.txt",
        "go": ("github.com/terraform-linters/tflint", "github.com/terraform-linters/tflint"),
    },
    "kube-linter": {
        "version": "0.8.3",
        "release": lambda v, p: f"{GH}/stackrox/kube-linter/releases/download/v{v}/kube-linter-{GO_NAMES[p][0]}{'_arm64' if p.endswith('aarch64') else ''}",
        "go": ("golang.stackrox.io/kube-linter", "golang.stackrox.io/kube-linter/cmd/kube-linter"),
    },
    "kubeconform": {
        "version": "0.8.0",
        "release": lambda v, p: f"{GH}/yannh/kubeconform/releases/download/v{v}/kubeconform-{GO_NAMES[p][0]}-{GO_NAMES[p][1]}.tar.gz",
        "checksums": lambda v: f"{GH}/yannh/kubeconform/releases/download/v{v}/CHECKSUMS",
        "go": ("github.com/yannh/kubeconform", "github.com/yannh/kubeconform/cmd/kubeconform"),
    },
    "kustomize": {
        "version": "5.8.1",
        "release": lambda v, p: f"{GH}/kubernetes-sigs/kustomize/releases/download/kustomize%2Fv{v}/kustomize_v{v}_{GO_NAMES[p][0]}_{GO_NAMES[p][1]}.tar.gz",
        "checksums": lambda v: f"{GH}/kubernetes-sigs/kustomize/releases/download/kustomize%2Fv{v}/checksums.txt",
        "go": ("sigs.k8s.io/kustomize/kustomize/v5", "sigs.k8s.io/kustomize/kustomize/v5"),
    },
    "osv-scanner": {
        "version": "2.7.1",
        "release": lambda v, p: f"{GH}/google/osv-scanner/releases/download/v{v}/osv-scanner_{GO_NAMES[p][0]}_{GO_NAMES[p][1]}",
        "checksums": lambda v: f"{GH}/google/osv-scanner/releases/download/v{v}/osv-scanner_SHA256SUMS",
        "go": ("github.com/google/osv-scanner/v2", "github.com/google/osv-scanner/v2/cmd/osv-scanner"),
    },
    # Raw binaries; the Linux ones are the static musl builds. No upstream checksum file.
    "squawk": {
        "version": "2.75.0",
        "release": lambda v, p: f"{GH}/sbdchd/squawk/releases/download/v{v}/squawk-{SQUAWK_NAMES[p]}",
        "pypi": ("squawk-cli", "2.75.0"),
    },
    # The language linters tangle owns: Ruff and ty publish a `.sha256` beside each asset, Biome
    # publishes none.
    "ruff": {
        "version": "0.17.7",
        "release": lambda v, p: f"{GH}/astral-sh/ruff/releases/download/{v}/ruff-{DIST_TRIPLES[p]}.tar.gz",
        "asset-sums": True,
    },
    "ty": {
        "version": "1.4.0",
        "release": lambda v, p: f"{GH}/astral-sh/ty/releases/download/{v}/ty-{DIST_TRIPLES[p]}.tar.gz",
        "asset-sums": True,
    },
    "biome": {
        "version": "2.6.11",
        "release": lambda v, p: f"{GH}/biomejs/biome/releases/download/{BIOME_TAG}{v}/biome-{BIOME_NAMES[p]}",
    },
    # oxlint publishes no checksum file; its archives name the binary after the
    # platform. tsgolint, which runs oxlint's type-aware rules, is released only on npm:
    # its GitHub release is empty.
    "oxlint": {
        "version": "1.100.0",
        "release": lambda v, p: (
            f"{GH}/oxc-project/oxc/releases/download/oxlint_v{v}/"
            f"oxlint-{DIST_TRIPLES[p]}.tar.gz"
        ),
        "member": lambda p: f"oxlint-{DIST_TRIPLES[p]}",
    },
    "tsgolint": {
        "version": "7.1.2000",
        "npm": lambda p: f"@oxlint-tsgolint/{TSGOLINT_NAMES[p]}",
    },
    "trufflehog": {
        "version": "3.100.1",
        "release": lambda v, p: f"{GH}/trufflesecurity/trufflehog/releases/download/v{v}/trufflehog_{v}_{GO_NAMES[p][0]}_{GO_NAMES[p][1]}.tar.gz",
        "checksums": lambda v: f"{GH}/trufflesecurity/trufflehog/releases/download/v{v}/trufflehog_{v}_checksums.txt",
    },
}

# checkov's transitive dependencies are not pinned upstream, so its lock is resolved as of a fixed
# date: the date is an input to the lock, like the version, and moves with every checkov bump.
# The resolver can differ between uv releases; `--check` names the uv the lock was made with.
CHECKOV = {"version": "3.3.29", "python": "3.12", "exclude-newer": "2026-12-04T00:00:00Z", "uv": "0.10.7"}

# Which wheel serves which platform, by its tag.
WHEEL_TAGS = {
    "macos-aarch64": ("macosx_11_0_arm64",),
    "macos-x86_64": ("macosx_10_9_x86_64", "macosx_10_12_x86_64"),
    "linux-x86_64": ("musllinux_1_1_x86_64", "musllinux_1_2_x86_64", "manylinux_2_17_x86_64", "manylinux2014_x86_64", "manylinux_2_28_x86_64"),
    "linux-aarch64": ("musllinux_1_1_aarch64", "musllinux_1_2_aarch64", "manylinux2014_aarch64", "manylinux_2_24_aarch64", "manylinux_2_17_aarch64"),
}


def fetch(url: str) -> bytes:
    # curl, as tangle itself fetches: it reads the system's certificates and proxy settings.
    return subprocess.run(
        ["curl", "--fail", "--silent", "--show-error", "--location", "--proto", "=https", url],
        capture_output=True, check=True,
    ).stdout


def binary_in(data: bytes, url: str, name: str) -> tuple[str | None, bytes]:
    """The member that is the tool's executable, and its bytes (`None` for a bare binary)."""
    candidates: list[tuple[str, bytes]] = []
    if url.endswith((".tar.gz", ".tgz")):
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
            for m in t.getmembers():
                if m.isfile() and Path(m.name).name == name:
                    candidates.append((m.name, t.extractfile(m).read()))
    elif url.endswith((".zip", ".whl")):
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for n in z.namelist():
                if Path(n).name == name and not n.endswith("/"):
                    candidates.append((n, z.read(n)))
    else:
        return None, data
    # A wheel ships the binary under `<dist>.data/scripts/`; prefer that over a Python shim.
    candidates.sort(key=lambda c: (".data/scripts/" not in c[0], -len(c[1])))
    if not candidates:
        sys.exit(f"{url}: no member named {name}")
    return candidates[0]


def upstream_sums(spec: dict, version: str) -> dict[str, str]:
    if spec.get("asset-sums"):
        sums = {}
        for platform in PLATFORMS:
            url = spec["release"](version, platform)
            sums[url.rsplit("/", 1)[1]] = fetch(url + ".sha256").decode().split()[0].lower()
        return sums
    if "checksums" not in spec:
        return {}
    sums = {}
    for line in fetch(spec["checksums"](version)).decode().splitlines():
        parts = line.split()
        if len(parts) >= 2:
            sums[parts[-1].lstrip("*").split("/")[-1]] = parts[0].lower()
    return sums


def _npm_tarball(package: str, version: str) -> tuple[str, bytes]:
    """Fetch a package's tarball, held to the sha512 the registry publishes."""
    dist = json.loads(fetch(f"https://registry.npmjs.org/{package}/{version}"))["dist"]
    url = str(dist["tarball"])
    data = fetch(url)
    got = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
    if got != dist["integrity"]:
        want = dist["integrity"]
        sys.exit(f"{package}@{version}: {got} differs from the registry's {want}")
    return url, data


def artifact(
    source: str, url: str, data: bytes, name: str, upstream: str | None
) -> dict[str, str]:
    sha = hashlib.sha256(data).hexdigest()
    if upstream is not None and upstream != sha:
        sys.exit(f"{url}: sha256 {sha} differs from upstream's {upstream}")
    member, binary = binary_in(data, url, name)
    out = {"source": source, "url": url, "sha256": sha}
    if member is not None:
        out["member"] = member
    out["binary-sha256"] = hashlib.sha256(binary).hexdigest()
    out["checked"] = "upstream" if upstream else "measured"
    return out


def wheels(project: str, version: str) -> dict[str, dict]:
    meta = json.loads(fetch(f"https://pypi.org/pypi/{project}/{version}/json"))
    by_platform = {}
    for platform, tags in WHEEL_TAGS.items():
        for tag in tags:
            hit = next((u for u in meta["urls"] if u["filename"].endswith(".whl") and tag in u["filename"]), None)
            if hit:
                by_platform[platform] = hit
                break
    return by_platform


def go_sum(module: str, version: str) -> str:
    text = fetch(f"https://sum.golang.org/lookup/{module}@v{version}").decode()
    for line in text.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[0] == module and parts[1] == f"v{version}":
            return parts[2]
    sys.exit(f"sum.golang.org has no sum for {module}@v{version}")


def toml_str(s: str) -> str:
    return json.dumps(s)


def _entries(
    name: str,
    platform: str,
    upstream: dict[str, str],
    pypi: dict[str, dict[str, Any]],
) -> list[dict[str, str]]:
    """List one tool's artifacts for one platform, in the order tangle tries them."""
    spec = TOOLS[name]
    version = spec["version"]
    member = spec["member"](platform) if "member" in spec else name
    entries = []
    if "release" in spec:
        url = spec["release"](version, platform)
        want = upstream.get(url.rsplit("/", 1)[1])
        entries.append(artifact("release", url, fetch(url), member, want))
    if "npm" in spec:
        url, data = _npm_tarball(spec["npm"](platform), version)
        sha = hashlib.sha256(data).hexdigest()
        entries.append(artifact("npm", url, data, member, sha))
    if platform in pypi:
        w = pypi[platform]
        data = fetch(w["url"])
        entries.append(artifact("pypi", w["url"], data, name, w["digests"]["sha256"]))
    return entries


def render() -> str:
    lines = [
        "# Generated by scripts/pin-tools.py — edit the versions there, not here.",
        "# Every outside tool tangle fetches, at the one version this tangle release tested,",
        "# with each artifact's sha256 and the sha256 of the binary it holds.",
        "",
    ]
    for name, spec in TOOLS.items():
        version = spec["version"]
        print(f"{name} {version}", file=sys.stderr)
        upstream = upstream_sums(spec, version)
        lines += [f"[tools.{toml_str(name)}]", f"version = {toml_str(version)}"]
        if "go" in spec:
            module, package = spec["go"]
            lines += [f"go = {{ module = {toml_str(module)}, package = {toml_str(package)}, sum = {toml_str(go_sum(module, version))} }}"]
        lines.append("")
        pypi = wheels(*spec["pypi"]) if "pypi" in spec else {}
        for platform in PLATFORMS:
            entries = _entries(name, platform, upstream, pypi)
            for e in entries:
                lines.append(f"[[tools.{toml_str(name)}.artifacts]]")
                lines.append(f"platform = {toml_str(platform)}")
                for k, v in e.items():
                    lines.append(f"{k} = {toml_str(v)}")
                lines.append("")
    lines += [
        '[tools."checkov"]',
        f"version = {toml_str(CHECKOV['version'])}",
        f"python = {toml_str(CHECKOV['python'])}",
        f'requirements = "checkov-{CHECKOV["version"]}.txt"',
        "",
    ]
    return "\n".join(lines)


# Biome's domain names as its configuration spells them.
def biome_domain_key(variant: str) -> str:
    return variant[0].lower() + variant[1:]


def biome_domain_deps(rule_rs: str) -> dict[str, list[str]]:
    """Each domain's trigger packages, from `RuleDomain::manifest_dependencies`."""
    body = rule_rs[rule_rs.index("fn manifest_dependencies"):]
    body = body[: body.index("\n    }\n")]
    return {
        biome_domain_key(arm.group(1)): re.findall(r'&\("([^"]+)"', arm.group(2))
        for arm in re.finditer(r"Self::(\w+) => &\[(.*?)\],", body, re.S)
    }


def biome_declared(source: str) -> list[tuple[str, set[str]]]:
    """Each rule a source file declares, with its domains. One declaration per chunk; doc examples
    inside it are skipped by taking only the declaration's own `name:` (the first after
    `declare_lint_rule!`)."""
    out = []
    for chunk in source.split("declare_lint_rule!")[1:]:
        decl = chunk.split("impl Rule for", 1)[0]
        name = re.search(r'^\s*name:\s*"([^"]+)"', decl, re.M)
        if name:
            out.append((name.group(1), {biome_domain_key(d) for d in re.findall(r"RuleDomain::(\w+)", decl)}))
    return out


def biome_rules() -> str:
    """Every stable Biome rule of the pinned version with its group and domains, and the packages
    that switch each domain on: from the npm package's configuration schema (which rules exist,
    in which group; `nursery` is not stable) and the tagged source (each rule's domains)."""
    version = TOOLS["biome"]["version"]
    with tarfile.open(fileobj=io.BytesIO(fetch(f"https://registry.npmjs.org/@biomejs/biome/-/biome-{version}.tgz")), mode="r:gz") as t:
        schema = json.load(t.extractfile("package/configuration_schema.json"))
    defs = schema.get("$defs") or schema["definitions"]
    groups = ["A11y", "Complexity", "Correctness", "Performance", "Security", "Style", "Suspicious"]
    stable = {
        name: group.lower()
        for group in groups
        for name in defs[group]["properties"]
        if name not in ("recommended", "all", "preset")
    }
    domains: dict[str, set[str]] = {}
    deps: dict[str, list[str]] = {}
    src = fetch(f"https://codeload.github.com/biomejs/biome/tar.gz/refs/tags/{BIOME_TAG}{version}")
    with tarfile.open(fileobj=io.BytesIO(src), mode="r:gz") as t:
        for m in t.getmembers():
            if not m.isfile():
                continue
            if "/crates/biome_analyze/src/rule.rs" in m.name:
                deps.update(biome_domain_deps(t.extractfile(m).read().decode()))
            elif re.search(r"/crates/biome_\w+_analyze/src/lint/\w+/\w+\.rs$", m.name):
                for name, found in biome_declared(t.extractfile(m).read().decode()):
                    if name in stable:
                        domains.setdefault(name, set()).update(found)
    missing = sorted(set(stable) - set(domains))
    if missing:
        sys.exit(f"biome: no source declaration found for {missing}")
    out = {
        "version": version,
        "domains": {k: deps[k] for k in sorted(deps)},
        "rules": [
            {"name": n, "group": stable[n], "domains": sorted(domains[n])}
            for n in sorted(stable, key=lambda n: (stable[n], n))
        ],
    }
    return json.dumps(out, indent=1) + "\n"


def _run(*args: str, stdin: str = "") -> str:
    """Run a program and return what it prints."""
    with subprocess.Popen(
        args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as p:
        out, _ = p.communicate(stdin)
    if p.returncode:
        sys.exit(f"{' '.join(args[:3])} failed")
    return out


def _uv(*args: str, stdin: str = "") -> str:
    """Run uv and return what it prints."""
    return _run("uv", *args, stdin=stdin)


def _ruff_rules() -> str:
    """Every stable rule code of the pinned Ruff, as the binary lists them."""
    version = TOOLS["ruff"]["version"]
    ruff = ("tool", "run", f"ruff@{version}")
    rules = json.loads(_uv(*ruff, "rule", "--all", "--output-format", "json"))
    codes = sorted(r["code"] for r in rules if r["code"] and "Stable" in r["status"])
    return json.dumps({"version": version, "codes": codes}, indent=1) + "\n"


def _oxlint_rules() -> str:
    """List the pinned oxlint's stable type-aware rules (`nursery` is not stable)."""
    version = TOOLS["oxlint"]["version"]
    out = _run("npx", "--yes", f"oxlint@{version}", "--rules", "--format=json")
    rules = sorted(
        f"{r['scope']}/{r['value']}"
        for r in json.loads(out)
        if r["type_aware"] and r["category"] != "nursery"
    )
    return json.dumps({"version": version, "rules": rules}, indent=1) + "\n"


def checkov_requirements() -> str:
    return _uv(
        "pip", "compile", "-", "--generate-hashes", "--universal", "--no-header",
        "--python-version", CHECKOV["python"], "--quiet", "--no-annotate",
        "--exclude-newer", CHECKOV["exclude-newer"],
        stdin=f"checkov=={CHECKOV['version']}\n",
    )


def main() -> None:
    files = {
        CATALOG / "catalog.toml": render(),
        CATALOG / f"checkov-{CHECKOV['version']}.txt": checkov_requirements(),
        CATALOG / "biome-rules.json": biome_rules(),
        CATALOG / "ruff-rules.json": _ruff_rules(),
        CATALOG / "oxlint-rules.json": _oxlint_rules(),
    }
    if "--check" in sys.argv:
        stale = [p for p, text in files.items() if not p.is_file() or p.read_text() != text]
        uv = subprocess.run(["uv", "--version"], capture_output=True, text=True).stdout.split()
        if stale and len(uv) > 1 and uv[1] != CHECKOV["uv"]:
            print(
                f"note: checkov's lock was resolved with uv {CHECKOV['uv']}, this is uv {uv[1]}: "
                "a resolver difference shows up as a stale lock",
                file=sys.stderr,
            )
        if stale:
            sys.exit(f"stale: {', '.join(str(p.relative_to(ROOT)) for p in stale)}")
        return
    CATALOG.mkdir(parents=True, exist_ok=True)
    for path, text in files.items():
        path.write_text(text)
        print(f"wrote {path.relative_to(ROOT)}", file=sys.stderr)


if __name__ == "__main__":
    main()
