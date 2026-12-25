#!/usr/bin/env bash
# Publish a release's npm packages to the registry npm is configured for: the four platform
# packages, then the root package that depends on them. Usage:
#   scripts/publish-npm.sh <version> <dir of npm pack tarballs>
#
# A published version is permanent, so a package the registry already has at this version is
# skipped: a re-run or a `tag` dispatch publishes only what is missing. Authentication is npm's
# own: trusted publishing (OIDC) in release.yml, the logged-in user anywhere else.
set -euo pipefail

version=${1:?usage: publish-npm.sh <version> <dir>}
version=${version#v}
dir=${2:?usage: publish-npm.sh <version> <dir>}
dir=$(cd "${dir}" && pwd) # npm reads a relative a/b.tgz as a GitHub repository
scope=@onerlaw
platforms=(linux-x64 linux-arm64 darwin-x64 darwin-arm64)
errors=$(mktemp)
trap 'rm -f "${errors}"' EXIT

# `npm view <spec> <field>`, printing nothing when the registry has no such package or version.
# Any other failure (network, registry) stops the run rather than passing for "not published".
view() {
  local out
  if out=$(npm view "$1" "$2" 2>"${errors}"); then
    printf '%s' "${out}"
  elif ! grep -q E404 "${errors}"; then
    cat "${errors}" >&2
    return 1
  fi
}

# The dist-tag for this version of a package whose `latest` is $1: `next` for a pre-release,
# `previous` for a version older than a stable `latest` (a tag finished late), otherwise
# `latest`.
dist_tag() {
  local current=$1 newest
  if [[ ${version} == *-* ]]; then echo next; return; fi
  if [[ ${current} == *-* ]]; then echo latest; return; fi
  newest=$(printf '%s\n%s\n' "${current}" "${version}" | sort -V | tail -n 1)
  if [[ ${newest} == "${version}" ]]; then echo latest; else echo previous; fi
}

publish() {
  local name=$1 file=$2 published latest tag
  published=$(view "${name}@${version}" version)
  if [[ ${published} == "${version}" ]]; then
    echo "kept ${name}@${version}: already published"
    return
  fi
  latest=$(view "${name}" dist-tags.latest)
  tag=$(dist_tag "${latest}")
  # Only stderr is captured: npm asks a logged-in user for 2FA only when stdout is a terminal.
  if { npm publish "${file}" --access public --tag "${tag}" 2>&1 >&3 | tee "${errors}" >&2; } 3>&1; then
    echo "published ${name}@${version} (${tag})"
    return
  fi
  # The registry can take a while to list a version it already accepted.
  if grep -q -i 'cannot publish over' "${errors}"; then
    echo "kept ${name}@${version}: already published"
    return
  fi
  echo "publish-npm: ${name}@${version} was not published" >&2
  return 1
}

root="${dir}/onerlaw-tangle-${version}.tgz"
for file in "${platforms[@]/#/${dir}/onerlaw-tangle-}"; do
  [[ -f "${file}-${version}.tgz" ]] || { echo "publish-npm: ${file}-${version}.tgz is missing" >&2; exit 1; }
done
[[ -f ${root} ]] || { echo "publish-npm: ${root} is missing" >&2; exit 1; }

# The root last: npm silently skips an optional dependency it cannot find, so a root published
# before its platform packages would install without a binary.
for platform in "${platforms[@]}"; do
  publish "${scope}/tangle-${platform}" "${dir}/onerlaw-tangle-${platform}-${version}.tgz"
done
publish "${scope}/tangle" "${root}"
