#!/usr/bin/env bash
# Checks that a version's CHANGELOG.md entries credit the people who did real
# work on them, and prints each credit that is missing. For every pull request
# an entry links, GitHub says who wrote it, which issues and earlier pull
# requests it links and who opened them, and who wrote its commits.
#
#   Who                                          Credit the entry needs
#   the pull request's author                    by @handle
#   the author of an issue it links              reported by @handle in #N
#   the author of an earlier pull request it is  based on #N by @handle
#     based on ("Based on #N", "Supersedes #N",
#     "Replaces #N", "Builds on #N")
#   anyone else who did real work in its         with @handle
#     commits: 10 or more changed lines in
#     non-merge commits (CREDITS_MIN_LINES), or
#     a Co-authored-by line on such a commit
#
# Nobody in .github/MAINTAINERS (one login per line), no bot (a login ending
# in [bot] or -bot) and no AI tool's account (Copilot, claude, cursoragent) is
# ever credited. An issue counts as linked when the pull request closes it
# ("Fixes #N") or names it with "Refs #N" or "Part of #N"; a plain mention
# doesn't. When the rules misjudge, an entry can say so in a comment GitHub
# doesn't show: <!-- credits: skip @handle -->.
#
#   ./scripts/credits.sh <version> [changelog]
#
# Exits non-zero when a credit is missing or GitHub can't be asked: a failed
# request never passes. It needs gh, signed in or given GH_TOKEN, and runs on
# macOS's bash 3.2.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo 'Usage: credits.sh <version> [changelog]' >&2
  exit 2
fi
version=$1
changelog=${2:-$root/CHANGELOG.md}
min_lines=${CREDITS_MIN_LINES:-10}

if [[ ! -f "$root/.github/MAINTAINERS" ]]; then
  echo 'credits.sh: .github/MAINTAINERS is missing' >&2
  exit 2
fi
maintainers=$(sed -e 's/#.*//' -e 's/[[:space:]@]//g' "$root/.github/MAINTAINERS" | tr '[:upper:]' '[:lower:]')
repo=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner --jq .nameWithOwner)}

# The version's entries, each joined onto one line.
entries=$(awk -v heading="## [$version]" '
  index($0, heading) == 1 { take = 1; next }
  take && (/^## \[/ || /^\[[^]]+\]: /) { exit }
  !take { next }
  /^- / { if (entry != "") print entry; entry = $0; next }
  /^[[:space:]]+[^[:space:]]/ && entry != "" { sub(/^[[:space:]]+/, ""); entry = entry " " $0; next }
  { if (entry != "") print entry; entry = "" }
  END { if (entry != "") print entry }' "$changelog")
if [[ -z "$entries" ]]; then
  echo "credits.sh: CHANGELOG.md has no entries for $version" >&2
  exit 2
fi

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

# True when the phrase $2 is in the text $1 and no longer login or number
# continues it.
has() { grep -qiE -- "(^|[^[:alnum:]-])$2([^[:alnum:]-]|$)" <<<"$1"; }

# Maintainers, bots and AI tools get no credit line.
uncredited() {
  local login
  login=$(lower "$1")
  [[ -z "$login" || "$login" == *"[bot]" || "$login" == *-bot || "$login" == app/* ]] && return 0
  case $login in copilot | claude | cursoragent) return 0 ;; esac
  grep -qxF -- "$login" <<<"$maintainers"
}

missing=0
# expect <entry> <pr> <login> <credit> [pattern]
expect() {
  local entry=$1 pr=$2 login=$3 credit=$4 pattern=${5:-$4} text=$1
  uncredited "$login" && return 0
  has "$entry" "credits: skip @$login" && return 0
  # "by @handle" must stand on its own, not inside a reporter's or an earlier
  # author's credit.
  if [[ $credit == "by @"* ]]; then
    text=$(sed -E 's/([Rr]eported|[Bb]ased on \[?#[0-9]+(\]\([^)]*\))?) by @[A-Za-z0-9-]+//g' <<<"$entry")
  fi
  if ! has "$text" "$pattern"; then
    echo "#$pr: missing \"$credit\""
    missing=1
  fi
}

# Numbers that follow one of the words in $2 in the text $1.
linked() {
  grep -oiE "(^|[^[:alnum:]])($2):?[[:space:]]+#[0-9]+" <<<"$1" | grep -oE '[0-9]+$' || true
}

while IFS= read -r entry; do
  # A "based on" link names an earlier pull request, not part of this change.
  own=$(sed -E 's/[Bb]ased on \[#[0-9]+\]\([^)]*\)//g' <<<"$entry")
  prs=$(grep -oiE "github\.com/$repo/pull/[0-9]+" <<<"$own" | grep -oE '[0-9]+$' | sort -un || true)
  for pr in $prs; do
    author=$(gh api "repos/$repo/pulls/$pr" --jq .user.login)
    expect "$entry" "$pr" "$author" "by @$author"
    body=$(gh api "repos/$repo/pulls/$pr" --jq '.body // ""')

    # Issues it fixes or refers to: credit whoever opened them.
    # shellcheck disable=SC2016 # $owner and the rest are GraphQL variables
    closing=$(gh api graphql -F owner="${repo%/*}" -F name="${repo#*/}" -F number="$pr" -f query='
      query($owner: String!, $name: String!, $number: Int!) {
        repository(owner: $owner, name: $name) {
          pullRequest(number: $number) { closingIssuesReferences(first: 50) { nodes { number } } }
        }
      }' --jq '.data.repository.pullRequest.closingIssuesReferences.nodes[].number')
    issues=$({
      printf '%s\n' "$closing"
      linked "$body" 'close[sd]?|fix(e[sd])?|resolve[sd]?|refs?|references|part of'
    } | grep -E '^[0-9]+$' | sort -un || true)
    for issue in $issues; do
      [[ "$issue" == "$pr" ]] && continue
      info=$(gh api "repos/$repo/issues/$issue" --jq '[.user.login, (.pull_request != null)] | @tsv')
      IFS=$'\t' read -r reporter is_pr <<<"$info"
      [[ "$is_pr" == true || "$(lower "$reporter")" == "$(lower "$author")" ]] && continue
      expect "$entry" "$pr" "$reporter" "reported by @$reporter"
    done

    # Earlier pull requests it builds on: credit whoever wrote them.
    for earlier in $(linked "$body" 'based on|supersedes|replaces|builds on' | sort -un); do
      [[ "$earlier" == "$pr" ]] && continue
      info=$(gh api "repos/$repo/issues/$earlier" --jq '[.user.login, (.pull_request != null)] | @tsv')
      IFS=$'\t' read -r original is_pr <<<"$info"
      [[ "$is_pr" != true || "$(lower "$original")" == "$(lower "$author")" ]] && continue
      # The number may be a Markdown link.
      expect "$entry" "$pr" "$original" "based on #$earlier by @$original" \
        "based on \\[?#$earlier(\\]\\([^)]*\\))? by @$original"
    done

    # Everyone else who did real work in its commits. Merge commits, which
    # only bring in another branch, don't count. "-" stands for a commit whose
    # email matches no account.
    commits=$(gh api --paginate "repos/$repo/pulls/$pr/commits" --jq '.[] | [.sha, (.author.login // "-"), (.parents | length)] | @tsv')
    contributions=''
    while IFS=$'\t' read -r sha login parents; do
      [[ -z "$sha" || "$parents" -gt 1 ]] && continue
      commit=$(gh api "repos/$repo/commits/$sha" --jq '[.stats.total, .commit.message] | @tsv')
      if [[ "$login" != - ]]; then contributions+="$login"$'\t'"${commit%%$'\t'*}"$'\n'; fi
      # Named in a Co-authored-by line: the author chose to share the commit.
      people=$(grep -oiE 'co-authored-by:[^<]*<[0-9]+\+[^@>]+@users\.noreply\.github\.com>' <<<"${commit#*$'\t'}" |
        sed -E 's/.*<[0-9]+\+([^@>]+)@.*/\1/' || true)
      for person in $people; do contributions+="$person"$'\t'"$min_lines"$'\n'; done
    done <<<"$commits"
    totals=$(awk -F'\t' 'NF == 2 { total[$1] += $2 } END { for (p in total) print p "\t" total[p] }' <<<"$contributions")
    while IFS=$'\t' read -r person total; do
      [[ -z "$person" || "$(lower "$person")" == "$(lower "$author")" ]] && continue
      [[ "$total" -lt "$min_lines" ]] && continue
      expect "$entry" "$pr" "$person" "with @$person"
    done <<<"$totals"
  done
done <<<"$entries"

if [[ $missing -ne 0 ]]; then
  echo "credits.sh: add the missing credits to the $version entries in CHANGELOG.md." >&2
  exit 1
fi
echo "Every $version entry credits the people who did the work."
