#!/usr/bin/env bash
# Publish a release's binaries as assets of its GitHub release: one tangle-<target>.tar.gz per
# platform and SHA256SUMS over them. (npm and PyPI get their packages from release.yml's own
# jobs.) An asset that finished uploading is never replaced; a re-run or a `tag` dispatch only
# repairs broken uploads and fills gaps.
#
#   GH_TOKEN=… GITHUB_REPOSITORY=owner/repo scripts/release-assets.sh <tag> <tarball-dir>
#   scripts/release-assets.sh --check-types <file>...   # the content-type rule, offline
#
# Content types matter because of Qlty: it downloads the first asset whose content type is an
# archive type and whose name carries the OS and CPU (qlty-check/src/tool/github.rs), with no
# name filter. So uploads go through the REST endpoint with an explicit type, and the last step
# asserts the four tarballs are the only assets Qlty would consider.
set -euo pipefail

readonly qlty_types=' application/octet-stream application/gzip application/x-gtar application/x-xz application/zip application/x-ms-dos-executable application/x-msdownload application/x-msdos-program '

asset_type() {
  case "${1##*/}" in
    *.tar.gz) echo application/x-gtar ;;
    SHA256SUMS) echo text/plain ;;
    *) echo "release-assets: no content type for ${1}" >&2; return 1 ;;
  esac
}

# Would Qlty consider this asset for some platform? Sets qlty to yes or no.
qlty=no
qlty_check() {
  local name type=$2
  name=$(printf '%s' "${1}" | tr '[:upper:]' '[:lower:]')
  qlty=no
  if [[ ${qlty_types} == *" ${type} "* && ${name} =~ linux|darwin|macos &&
    ${name} =~ x86_64|amd64|x64|64bit|64-bit|aarch64|arm64|armv8|armv7|armv6 ]]; then
    qlty=yes
  fi
}

if [[ ${1:-} == --check-types ]]; then
  shift
  bad=0
  for f in "$@"; do
    type=$(asset_type "${f}")
    want=no
    [[ ${f##*/} == tangle-*.tar.gz ]] && want=yes
    qlty_check "${f##*/}" "${type}"
    got=${qlty}
    printf '%-60s %-28s qlty=%s\n' "${f##*/}" "${type}" "${got}"
    [[ ${got} == "${want}" ]] || { echo "  ^ Qlty would ${got/no/not }pick this up" >&2; bad=1; }
  done
  exit "${bad}"
fi

tag=${1:?usage: release-assets.sh <tag> <tarball-dir>}
dist=${2:?usage: release-assets.sh <tag> <tarball-dir>}
repo=${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is not set}
version=${tag#v}
here=$(cd "$(dirname "$0")" && pwd)

shopt -s nullglob
tarballs=("${dist}"/tangle-*.tar.gz)
shopt -u nullglob
if (( ${#tarballs[@]} != 4 )); then
  echo "release-assets: want 4 tarballs in ${dist}; have ${#tarballs[@]}" >&2
  exit 1
fi

if ! gh release view "${tag}" --repo "${repo}" >/dev/null 2>&1; then
  # A pre-release, or an older tag finished by a dispatch, must not become "Latest".
  prerelease=(--latest=false)
  case "${version}" in
    *-*) prerelease+=(--prerelease) ;;
    *)
      newest=$(gh api --paginate "repos/${repo}/tags" --jq '.[].name' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1)
      [[ ${newest} != "${tag}" ]] || prerelease=(--latest=true)
      ;;
  esac
  gh release create "${tag}" --repo "${repo}" --verify-tag --title "${tag}" --generate-notes ${prerelease[@]+"${prerelease[@]}"}
fi
id=$(gh api "repos/${repo}/releases/tags/${tag}" --jq .id)

# "<asset id>\t<name>\t<state>" for every asset the release holds now.
# done holds the names of the uploaded ones, one per line with a leading newline, so
# [[ ${done} == *$'\n'"${name}"$'\n'* ]] asks whether an asset finished uploading.
remote=
done=
refresh() {
  remote=$(gh api --paginate "repos/${repo}/releases/${id}/assets" --jq '.[] | [.id, .name, .state] | @tsv')
  done=$'\n'$(awk -F '\t' '$3 == "uploaded" { print $2 }' <<<"${remote}")$'\n'
}
asset_id() { awk -F '\t' -v n="${1}" '$2 == n { print $1 }' <<<"${remote}"; }

upload() {
  local file=$1 name=${1##*/} type
  type=$(asset_type "${file}")
  gh api --method POST -H "Content-Type: ${type}" \
    "https://uploads.github.com/repos/${repo}/releases/${id}/assets?name=${name}" \
    --input "${file}" --jq .name >/dev/null
  echo "uploaded ${name} (${type})"
}

refresh
# An asset left by an interrupted upload never became downloadable, so nobody pinned it.
unfinished=$(awk -F '\t' '$3 != "uploaded" && $1 != "" { print $1 "\t" $2 }' <<<"${remote}")
while IFS=$'\t' read -r aid name; do
  [[ -n ${aid} ]] || continue
  gh api --method DELETE "repos/${repo}/releases/assets/${aid}"
  echo "deleted ${name}: an unfinished upload"
done <<<"${unfinished}"
refresh

# Keep what finished uploading: the local copy becomes the published bytes.
fetched=$(mktemp -d)
trap 'rm -rf "${fetched}"' EXIT
for file in "${tarballs[@]}"; do
  name=${file##*/}
  if [[ ${done} == *$'\n'"${name}"$'\n'* ]]; then
    gh release download "${tag}" --repo "${repo}" --pattern "${name}" --dir "${fetched}" --clobber
    mv "${fetched}/${name}" "${file}"
    echo "kept ${name}: already published"
  fi
done

for file in "${tarballs[@]}"; do
  [[ ${done} == *$'\n'"${file##*/}"$'\n'* ]] || upload "${file}"
done
refresh

# SHA256SUMS last, over every tarball, written once they are all uploaded; since uploaded assets
# are kept byte for byte, a published SHA256SUMS never changes (the replace below is a guard).
for file in "${tarballs[@]}"; do
  [[ ${done} == *$'\n'"${file##*/}"$'\n'* ]] || { echo "release-assets: ${file##*/} is not uploaded" >&2; exit 1; }
done
mkdir -p "${dist}/sums"
python3 "${here}/package.py" sums "${tarballs[@]}" >"${dist}/sums/SHA256SUMS"
if [[ ${done} == *$'\n'SHA256SUMS$'\n'* ]]; then
  gh release download "${tag}" --repo "${repo}" --pattern SHA256SUMS --dir "${fetched}" --clobber
  if ! cmp -s "${fetched}/SHA256SUMS" "${dist}/sums/SHA256SUMS"; then
    sums_id=$(asset_id SHA256SUMS)
    gh api --method DELETE "repos/${repo}/releases/assets/${sums_id}"
    upload "${dist}/sums/SHA256SUMS"
  fi
else
  upload "${dist}/sums/SHA256SUMS"
fi
cat "${dist}/sums/SHA256SUMS"

# What Qlty will see: the four tarballs are the only platform-named archive assets.
listing=$(gh api --paginate "repos/${repo}/releases/${id}/assets" --jq '.[] | [.name, .state, .content_type] | @tsv')
candidates=()
while IFS=$'\t' read -r name state type; do
  [[ ${state} == uploaded ]] || { echo "release-assets: ${name} is ${state}" >&2; exit 1; }
  qlty_check "${name}" "${type}"
  if [[ ${qlty} == yes ]]; then candidates+=("${name}"); fi
done <<<"${listing}"
want=$(printf '%s\n' "${tarballs[@]##*/}" | sort)
got=$(printf '%s\n' ${candidates[@]+"${candidates[@]}"} | sort)
if [[ ${got} != "${want}" ]]; then
  printf 'release-assets: Qlty would choose among:\n%s\nnot exactly:\n%s\n' "${got}" "${want}" >&2
  echo "An asset added by hand: delete it and re-run." >&2
  exit 1
fi
echo "release-assets: ${tag} holds ${#tarballs[@]} tarballs and SHA256SUMS; Qlty sees only the tarballs"
