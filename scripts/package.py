#!/usr/bin/env python3
"""Package a built `tangle` binary for each channel a repository pins it through.

    package.py npm-platform <binary> <target> <version> <out-dir>
    package.py npm-root <version> <out-dir>
    package.py wheel <binary> <target> <version> <out-dir>
    package.py sums <file>... > SHA256SUMS

release.yml publishes the npm packages to npm and the wheels to PyPI (see README
"Install"). npm: one `@onerlaw/tangle-<os>-<cpu>` package per platform holding the
binary, and the `@onerlaw/tangle` package whose optional dependencies pin each one at
the same version, so npm installs only the matching one (as Biome ships). Python: one
`onerlaw-tangle` wheel per platform with the binary as its script (as Ruff ships). npm
and uv lockfiles record each package's hash, so a repository pins tangle by version and
checksum through a package manager it already trusts. Standard library only.

Every package carries the repository's LICENSE: beside `package.json` in an npm
package, and in the `.dist-info` directory of a wheel.
"""

import base64
import hashlib
import json
import os
import re
import shutil
import stat
import sys
import zipfile
from pathlib import Path

SCOPE = "@onerlaw"
NAME = "tangle"
PYPI_NAME = "onerlaw-tangle"
REPOSITORY = "https://github.com/honerlaw/tangle"
LICENSE = "MIT"
DESCRIPTION = "One conventions engine for every repository: import graph rules, file shape, declarative checks and pinned linters."

# Rust target -> (npm os, npm cpu, wheel platform tags). Linux binaries are static (musl), so
# one wheel serves glibc and musl systems alike.
TARGETS = {
    "x86_64-unknown-linux-musl": ("linux", "x64", "manylinux_2_17_x86_64.manylinux2014_x86_64.musllinux_1_1_x86_64"),
    "aarch64-unknown-linux-musl": ("linux", "arm64", "manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64"),
    "x86_64-apple-darwin": ("darwin", "x64", "macosx_10_12_x86_64"),
    "aarch64-apple-darwin": ("darwin", "arm64", "macosx_11_0_arm64"),
}

# Fixed timestamp (the zip epoch) so a wheel's bytes depend only on its contents.
ZIP_TIME = (1980, 1, 1, 0, 0, 0)


def semver(version):
    """`v0.2.0-rc.1` -> `0.2.0-rc.1`."""
    v = version.removeprefix("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?", v):
        sys.exit(f"package.py: not a version: {version}")
    return v


def pep440(version):
    """`0.2.0-rc.1` -> `0.2.0rc1`, `0.2.0-alpha.2` -> `0.2.0a2`, `0.2.0-beta.1` -> `0.2.0b1`."""
    v = semver(version)
    m = re.fullmatch(r"(\d+\.\d+\.\d+)(?:-(alpha|a|beta|b|rc)\.?(\d+))?", v)
    if not m:
        sys.exit(f"package.py: {v} has no PEP 440 form (use -alpha.N, -beta.N or -rc.N)")
    base, pre, n = m.groups()
    if not pre:
        return base
    short = {"alpha": "a", "a": "a", "beta": "b", "b": "b", "rc": "rc"}[pre]
    return f"{base}{short}{n}"


def target(t):
    if t not in TARGETS:
        sys.exit(f"package.py: unknown target {t} (known: {', '.join(TARGETS)})")
    return TARGETS[t]


def write_json(path, data):
    with open(path, "w") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


def license_text() -> bytes:
    """Return the repository's LICENSE, which every package carries."""
    path = Path(__file__).resolve().parent.parent / "LICENSE"
    if not path.is_file():
        sys.exit(f"package.py: {path} is missing: every package carries it")
    return path.read_bytes()


def npm_platform(binary, rust_target, version, out):
    license_bytes = license_text()
    os_name, cpu, _ = target(rust_target)
    pkg = os.path.join(out, f"{NAME}-{os_name}-{cpu}")
    os.makedirs(os.path.join(pkg, "bin"), exist_ok=True)
    dest = os.path.join(pkg, "bin", NAME)
    shutil.copyfile(binary, dest)
    os.chmod(dest, 0o755)
    Path(pkg, "LICENSE").write_bytes(license_bytes)
    write_json(os.path.join(pkg, "package.json"), {
        "name": f"{SCOPE}/{NAME}-{os_name}-{cpu}",
        "version": semver(version),
        "description": f"The {os_name}-{cpu} binary for {SCOPE}/{NAME}.",
        "license": LICENSE,
        "repository": {"type": "git", "url": f"git+{REPOSITORY}.git"},
        "os": [os_name],
        "cpu": [cpu],
        "files": ["bin/"],
        "preferUnplugged": True,
    })
    print(pkg)


def npm_root(version, out):
    license_bytes = license_text()
    here = os.path.dirname(os.path.abspath(__file__))
    template = os.path.join(here, "..", "packaging", "npm", NAME)
    pkg = os.path.join(out, NAME)
    shutil.copytree(template, pkg, dirs_exist_ok=True)
    Path(pkg, "LICENSE").write_bytes(license_bytes)
    v = semver(version)
    meta_path = os.path.join(pkg, "package.json")
    with open(meta_path) as f:
        meta = json.load(f)
    meta["version"] = v
    meta["optionalDependencies"] = {
        f"{SCOPE}/{NAME}-{os_name}-{cpu}": v for os_name, cpu, _ in TARGETS.values()
    }
    write_json(meta_path, meta)
    print(pkg)


def record_hash(data):
    digest = hashlib.sha256(data).digest()
    return "sha256=" + base64.urlsafe_b64encode(digest).rstrip(b"=").decode()


def wheel(binary, rust_target, version, out):
    license_bytes = license_text()
    _, _, plat = target(rust_target)
    v = pep440(version)
    dist = PYPI_NAME.replace("-", "_")
    tag = f"py3-none-{plat}"
    name = os.path.join(out, f"{dist}-{v}-{tag}.whl")
    with open(binary, "rb") as f:
        exe = f.read()
    readme = (
        f"{DESCRIPTION}\n\n"
        "It checks Rust, TypeScript/JavaScript and Python repositories. Each wheel "
        "holds the prebuilt binary for one platform (Linux and macOS, x86_64 and "
        "arm64).\n\n"
        f"```sh\nuv add --dev {PYPI_NAME}\nuv run {NAME} check\n```\n\n"
        f"Without adding it to a project: `uvx --from {PYPI_NAME} {NAME} check`.\n\n"
        f"Documentation: {REPOSITORY}#readme\n"
    )
    metadata = "\n".join([
        "Metadata-Version: 2.1",
        f"Name: {PYPI_NAME}",
        f"Version: {v}",
        f"Summary: {DESCRIPTION}",
        f"License: {LICENSE}",
        f"Project-URL: Repository, {REPOSITORY}",
        "Requires-Python: >=3.8",
        "Description-Content-Type: text/markdown",
        "",
        readme,
    ])
    wheel_meta = "Wheel-Version: 1.0\nGenerator: tangle scripts/package.py\nRoot-Is-Purelib: false\n" + "".join(
        f"Tag: py3-none-{p}\n" for p in plat.split(".")
    )
    files = [
        (f"{dist}-{v}.data/scripts/{NAME}", exe, 0o755),
        (f"{dist}-{v}.dist-info/METADATA", metadata.encode(), 0o644),
        (f"{dist}-{v}.dist-info/WHEEL", wheel_meta.encode(), 0o644),
        # No `License-File` header: core metadata defines it only from version 2.4.
        (f"{dist}-{v}.dist-info/LICENSE", license_bytes, 0o644),
    ]
    record_name = f"{dist}-{v}.dist-info/RECORD"
    record = "".join(f"{p},{record_hash(d)},{len(d)}\n" for p, d, _ in files) + f"{record_name},,\n"
    files.append((record_name, record.encode(), 0o644))
    os.makedirs(out, exist_ok=True)
    with zipfile.ZipFile(name, "w", zipfile.ZIP_DEFLATED) as z:
        for path, data, mode in files:
            info = zipfile.ZipInfo(path, ZIP_TIME)
            info.external_attr = (stat.S_IFREG | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)
    print(name)


def sums(paths):
    for p in sorted(paths, key=os.path.basename):
        with open(p, "rb") as f:
            print(f"{hashlib.sha256(f.read()).hexdigest()}  {os.path.basename(p)}")


def main(argv):
    if not argv:
        sys.exit(__doc__)
    match argv:
        case ["npm-platform", binary, rust_target, version, out]:
            npm_platform(binary, rust_target, version, out)
        case ["npm-root", version, out]:
            npm_root(version, out)
        case ["wheel", binary, rust_target, version, out]:
            wheel(binary, rust_target, version, out)
        case ["sums", _, *_]:
            sums(argv[1:])
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
