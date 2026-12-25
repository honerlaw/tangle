#!/usr/bin/env bash
# Run once, by hand, before the first release from CI: npm registers a trusted publisher only
# for a package that already exists. Publishes the latest GitHub release's npm packages under
# your npm login, then registers release.yml as each package's trusted publisher.
#
#   bootstrap-npm.sh            # build and verify everything, publish nothing
#   bootstrap-npm.sh --publish  # publish and register (permanent)
#
# Safe to re-run: published packages are skipped, and a package already tied to
# release.yml is left alone. Merge within 2 days of registering: an unused publisher expires.
set -euo pipefail

mode=${1:-}
[[ -z ${mode} || ${mode} == --publish ]] || { echo "usage: bootstrap-npm.sh [--publish]" >&2; exit 1; }
repo=honerlaw/tangle
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT

npm_version=$(npm --version)
if [[ $(printf '%s\n' 11.15.0 "${npm_version}" | sort -V | head -n 1) != 11.15.0 ]]; then
  echo "npm ${npm_version} has no 'npm trust'; it needs 11.15.0 or later" >&2
  exit 1
fi

tag=$(gh release view --repo "${repo}" --json tagName --jq .tagName)
version=${tag#v}
packages=$(gh release view "${tag}" --repo "${repo}" --json assets --jq '[.assets[].name | select(startswith("onerlaw-tangle-"))] | length')
if (( packages == 0 )); then
  echo "${tag} carries no npm packages: it was cut after registry publishing. See README \"Recovery\"" >&2
  exit 1
fi

echo "== ${tag}: the four platform packages, as released"
gh release download "${tag}" --repo "${repo}" --dir "${work}" \
  --pattern 'onerlaw-tangle-linux-*.tgz' --pattern 'onerlaw-tangle-darwin-*.tgz' --pattern SHA256SUMS
(cd "${work}" && grep -E ' onerlaw-tangle-(linux|darwin)-' SHA256SUMS >wanted && [[ $(wc -l <wanted) -eq 4 ]] && shasum -a 256 -c wanted)

echo "== the root package, depending on them by version"
python3 "${root}/scripts/package.py" npm-root "${version}" "${work}" >/dev/null
git -C "${root}" show "${tag}:LICENSE" >"${work}/tangle/LICENSE" # the license this version shipped with
(cd "${work}" && npm pack --silent ./tangle)
tar -xzOf "${work}/onerlaw-tangle-${version}.tgz" package/package.json

if [[ ${mode} != --publish ]]; then
  echo "== verified; nothing published. Run again with --publish to publish ${version} to npm."
  exit 0
fi

user=$(npm whoami) || { echo "not logged in to npm: run 'npm login' first" >&2; exit 1; }
echo "== publishing ${version} as ${user}"
"${root}/scripts/publish-npm.sh" "${version}" "${work}"

echo "== trusted publishers. When npm asks for 2FA, choose to skip it for the next 5 minutes."
names=(tangle-linux-x64 tangle-linux-arm64 tangle-darwin-x64 tangle-darwin-arm64 tangle)
failed=()
for name in "${names[@]}"; do
  # npm's documentation gives both one and ten as the limit per package, so look before adding
  # one. The first call is not captured: npm asks for 2FA only when stdout is a terminal. When the
  # second still cannot tell, nothing is registered, because that could add a duplicate.
  npm trust list "@onerlaw/${name}" || true
  if ! listed=$(npm trust list "@onerlaw/${name}"); then
    failed+=("${name}")
    continue
  fi
  if [[ ${listed} == *release.yml* ]]; then
    echo "@onerlaw/${name}: already tied to release.yml"
    continue
  fi
  npm trust github "@onerlaw/${name}" --repo "${repo}" --file release.yml --env release --allow-publish --yes || failed+=("${name}")
  sleep 2 # npm's documented pace for several packages
done
echo "== trusted publishers now"
for name in "${names[@]}"; do
  echo "@onerlaw/${name}:"
  npm trust list "@onerlaw/${name}" || true
done
if (( ${#failed[@]} > 0 )); then
  echo "not registered by this run: ${failed[*]}" >&2
  echo "Fine for each one the list above ties to release.yml and that is under 2 days old. Otherwise" >&2
  echo "remove any expired one (npm trust revoke @onerlaw/<name> --id=<id>) and run this again," >&2
  echo "choosing to skip 2FA for 5 minutes when npm asks." >&2
  exit 1
fi
echo "== done. Merge the pull request within 2 days, or these trusted publishers expire. To renew an"
echo "expired one: npm trust revoke @onerlaw/<name> --id=<id>, then run this again."
