#!/usr/bin/env python3
"""Set tangle's release version everywhere a release names it.

    set-version.py <version>

semantic-release runs this in its prepare step (see .releaserc.json) with the version it
derived from the commits, then commits the files it changed and tags that commit. It sets:

- `[workspace.package] version` in Cargo.toml, which every crate inherits;
- the `version` of each workspace member in Cargo.lock (the entries with no `source`), so a
  `--locked` build of the tag needs no lockfile update;
- `latest_version` and `known_good_version` of the Qlty plugin;
- the release pins the README shows (the npm package URL, the four wheel URLs with the version in
  its PEP 440 form, `cargo install … --tag v…` and the Qlty snippet), and the plugin version
  `scripts/qlty-smoke.sh` enables.

A version with no PEP 440 form (package.py's rule) is refused, since the wheels need one.

Standard library only, so the release job needs nothing but Python and Node.
"""

import re
import sys
from pathlib import Path

from package import pep440  # scripts/package.py: the wheel version rule

SEMVER = re.compile(
    r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
)
ROOT = Path(__file__).resolve().parent.parent


def substitute(path, pattern, replacement, expected, flags=re.MULTILINE):
    """Replace `pattern` in `path`, failing unless it matched exactly `expected` times."""
    text = path.read_text()
    new, count = re.subn(pattern, replacement, text, flags=flags)
    if count != expected:
        sys.exit(f"set-version.py: {path.relative_to(ROOT)}: expected {expected} match(es) of {pattern!r}, found {count}")
    path.write_text(new)


def workspace_members(cargo_toml):
    """Package names of the workspace's member crates, read from each crate's manifest."""
    names = []
    for manifest in sorted((ROOT / "crates").glob("*/Cargo.toml")):
        m = re.search(r'^\[package\]\s*\nname = "([^"]+)"', manifest.read_text(), re.MULTILINE)
        if not m:
            sys.exit(f"set-version.py: no package name in {manifest.relative_to(ROOT)}")
        names.append(m.group(1))
    if not names:
        sys.exit("set-version.py: no workspace members under crates/")
    return names


def set_lock(version, members):
    """Set each member's version in Cargo.lock; a member entry has no `source` line."""
    path = ROOT / "Cargo.lock"
    blocks = path.read_text().split("\n[[package]]\n")
    seen = set()
    for i, block in enumerate(blocks):
        m = re.match(r'name = "([^"]+)"\nversion = "[^"]+"\n', block)
        if m and m.group(1) in members and "\nsource = " not in block:
            blocks[i] = re.sub(r'^version = "[^"]+"', f'version = "{version}"', block, count=1, flags=re.MULTILINE)
            seen.add(m.group(1))
    missing = sorted(set(members) - seen)
    if missing:
        sys.exit(f"set-version.py: Cargo.lock has no entry for {', '.join(missing)}")
    path.write_text("\n[[package]]\n".join(blocks))


def main():
    if len(sys.argv) != 2 or not SEMVER.fullmatch(sys.argv[1]):
        sys.exit("usage: set-version.py <semver>, for example 0.2.0")
    version = sys.argv[1]
    wheel_version = pep440(version)
    members = workspace_members(ROOT / "Cargo.toml")
    substitute(ROOT / "Cargo.toml", r'(\[workspace\.package\]\nversion = ")[^"]+(")', rf"\g<1>{version}\g<2>", 1)
    set_lock(version, members)
    plugin = ROOT / "qlty/plugins/linters/tangle/plugin.toml"
    substitute(plugin, r'^(latest_version = ")[^"]+(")', rf"\g<1>{version}\g<2>", 1)
    substitute(plugin, r'^(known_good_version = ")[^"]+(")', rf"\g<1>{version}\g<2>", 1)
    readme = ROOT / "README.md"
    substitute(readme, r"(--tag )v[^ ]+( tangle-cli)", rf"\g<1>v{version}\g<2>", 1)
    download = r"(releases/download/)v[^/\s]+"
    substitute(readme, download + r"(/onerlaw-tangle-)\d[^/\s]*?(\.tgz)", rf"\g<1>v{version}\g<2>{version}\g<3>", 1)
    substitute(readme, download + r"(/onerlaw_tangle-)[^-/\s]+(-py3-none-)", rf"\g<1>v{version}\g<2>{wheel_version}\g<3>", 4)
    substitute(readme, r'(repository = "https://github\.com/honerlaw/tangle"\ntag = ")v[^"]+(")', rf"\g<1>v{version}\g<2>", 1)
    substitute(readme, r'(\[\[plugin\]\]\nname = "tangle"\nversion = ")[^"]+(")', rf"\g<1>{version}\g<2>", 1)
    smoke = ROOT / "scripts/qlty-smoke.sh"
    substitute(smoke, r'(\[\[plugin\]\]\nname = "tangle"\nversion = ")[^"]+(")', rf"\g<1>{version}\g<2>", 1)
    print(f"set-version.py: {version}")


if __name__ == "__main__":
    main()
