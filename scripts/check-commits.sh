#!/usr/bin/env bash
# Hold a pull request to Conventional Commits, so semantic-release can derive the next version
# from whatever lands on main: the PR title (a squash merge's subject) and every non-merge
# commit subject in the range (what a merge or rebase lands).
#
#   PR_TITLE='feat: …' scripts/check-commits.sh <base-sha> <head-sha>
#   scripts/check-commits.sh --subject 'fix(cli): …'     # check one line
set -euo pipefail

readonly types='feat|fix|perf|refactor|docs|test|build|ci|chore|revert|style'
readonly pattern="^(${types})(\([a-z0-9][a-z0-9._/-]*\))?!?: [^ ].*"
# GitHub's Revert button writes `Revert "<subject>"`, which semantic-release reads as a revert.
readonly revert_pattern='^Revert ".+"$'

bad=0
check() {
  local what=$1 line=$2
  if [[ ! ${line} =~ ${pattern} && ! ${line} =~ ${revert_pattern} ]]; then
    printf '%s is not a Conventional Commit: %s\n' "${what}" "${line}" >&2
    bad=1
  fi
}

if [[ ${1:-} == --subject ]]; then
  check subject "${2:?usage: check-commits.sh --subject <line>}"
  exit "${bad}"
fi

base=${1:?usage: PR_TITLE=… check-commits.sh <base-sha> <head-sha>}
head=${2:?usage: PR_TITLE=… check-commits.sh <base-sha> <head-sha>}
check 'PR title' "${PR_TITLE:?PR_TITLE is not set}"
subjects=$(git log --no-merges --format='%h %s' "${base}..${head}")
while IFS= read -r line; do
  [[ -n ${line} ]] || continue
  check "commit ${line%% *}" "${line#* }"
done <<<"${subjects}"

if (( bad )); then
  printf 'Use <type>(<scope>)?!?: <subject>, with type one of: %s.\n' "${types//|/, }" >&2
  printf 'feat releases a minor version, fix and perf a patch, ! or BREAKING CHANGE a major.\n' >&2
fi
exit "${bad}"
