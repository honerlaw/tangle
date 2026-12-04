#!/usr/bin/env bash
# Package a local tangle build for npm and PyPI exactly as release.yml does, install both into
# throwaway projects with lockfiles, and run the installed `tangle`. Usage:
#   scripts/package-smoke.sh <tangle binary> <rust target>
set -euo pipefail

bin_dir=$(dirname "${1}")
binary=$(cd "${bin_dir}" && pwd)/${1##*/}
target=${2}
repo=$(cd "$(dirname "${0}")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT
version=v0.0.0-rc.1
want=$("${binary}" --version)

mkdir -p "${work}/npm" "${work}/pypi" "${work}/npm-project" "${work}/py-project"
python3 "${repo}/scripts/package.py" npm-platform "${binary}" "${target}" "${version}" "${work}/npm" >/dev/null
python3 "${repo}/scripts/package.py" npm-root "${version}" "${work}/npm" >/dev/null
python3 "${repo}/scripts/package.py" wheel "${binary}" "${target}" "${version}" "${work}/pypi" >/dev/null
(cd "${work}/npm" && npm pack --silent ./tangle-* ./tangle >/dev/null)

# npm: the root package plus this platform's package, pinned with integrity hashes.
cd "${work}/npm-project"
echo '{"name": "smoke", "private": true}' >package.json
npm install --silent --save-dev --save-exact --no-audit --no-fund "${work}"/npm/*.tgz
grep -q '"integrity": "sha512-' package-lock.json
got=$(npx --no-install tangle --version)
[[ "${got}" = "${want}" ]] || { echo "npm: got '${got}', want '${want}'" >&2; exit 1; }
set +e
npx --no-install tangle check --only no-such-rule >/dev/null 2>&1
code=$?
set -e
[[ "${code}" = 2 ]] || { echo "npm: exit code ${code} not passed through (want 2)" >&2; exit 1; }

# PyPI: the wheel in a fresh virtual environment.
python3 -m venv "${work}/py-project/venv"
"${work}/py-project/venv/bin/pip" install --quiet --no-index "${work}"/pypi/*.whl
got=$("${work}/py-project/venv/bin/tangle" --version)
[[ "${got}" = "${want}" ]] || { echo "pypi: got '${got}', want '${want}'" >&2; exit 1; }

echo "package smoke: npm and PyPI installs both run ${want}"
