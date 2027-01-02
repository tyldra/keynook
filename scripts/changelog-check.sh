#!/usr/bin/env bash
# Checks CHANGELOG.md on every pull request, before a mistake can reach a release:
#
# - Unreleased and the newest version use the known headings, in order, none of them empty.
# - The newest version passes scripts/release-notes.sh, which builds its release page.
# - In the pull request that adds a version, every entry links its pull request.
# - README.md links downloads of the newest version, or of the one before it.
# - A pull request titled feat, fix, perf or with a "!" changes CHANGELOG.md, or has a line
#   in its description that says why not: "No changelog: <reason>". The scopes ci, release,
#   scripts and test are left out: users don't see those.
#
#   ./scripts/changelog-check.sh [base]
#
# base is the commit to compare with; without it only the first two are checked.
# PR_TITLE and PR_BODY hold the pull request's title and description.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
base=${1:-}
failed=0
problem() {
  echo "changelog-check.sh: $*" >&2
  failed=1
}

# section <heading>: what is under it, up to the next version.
section() {
  awk -v heading="$1" '
    index($0, heading) == 1 { take = 1; next }
    take && (/^## / || /^\[[^]]+\]: /) { exit }
    take { print }' CHANGELOG.md
}

# headings: reads a section and prints what is wrong with its headings.
headings() {
  awk '
    BEGIN {
      n = split("Action needed|Security|Highlights|Added|Changed|Deprecated|Removed|Fixed", names, "|")
      for (i = 1; i <= n; i++) rank[names[i]] = i
    }
    function close_last() { if (name != "" && !filled) print "\"### " name "\" is empty" }
    /^### / {
      close_last()
      name = substr($0, 5); filled = 0
      if (!(name in rank)) { print "\"### " name "\" is not one of its headings"; next }
      if (rank[name] == last) print "\"### " name "\" is there twice"
      else if (rank[name] < last) print "\"### " name "\" comes too late"
      last = rank[name]
      next
    }
    NF { filled = 1 }
    END { close_last() }'
}

# unlinked: reads a section and prints the entries without a pull request link. What people
# must do and the highlights repeat entries that have one.
unlinked() {
  awk '
    function flush() { if (entry != "" && entry !~ /\/pull\/[0-9]+\)/) print entry; entry = "" }
    /^#/ { flush(); skip = ($0 == "### Action needed" || $0 == "### Highlights"); next }
    skip { next }
    /^- / { flush(); entry = $0; next }
    /^$/ { flush(); next }
    entry != "" { sub(/^ +/, ""); entry = entry " " $0 }
    END { flush() }'
}

grep -q '^## \[Unreleased\]' CHANGELOG.md || problem 'CHANGELOG.md has no "## [Unreleased]"'
newest=$(sed -n 's/^## \[\([0-9][^]]*\)\].*/\1/p' CHANGELOG.md | head -n 1)

for version in Unreleased $newest; do
  while IFS= read -r line; do
    if [ -n "$line" ]; then problem "$version: $line"; fi
  done <<<"$(section "## [$version]" | headings)"
done
if [ -n "$newest" ]; then ./scripts/release-notes.sh "$newest" >/dev/null || failed=1; fi

# A release pull request is merged before its files exist, so the README may still link the
# version before the newest; anything older, or a name that disagrees with its link, is a mistake.
if [ -f README.md ]; then
  recent=$(sed -n 's/^## \[\([0-9][^]]*\)\].*/\1/p' CHANGELOG.md | head -n 2)
  while IFS=/ read -r tag name; do
    if [ -z "$tag" ]; then continue; fi
    if ! grep -qxF -- "${tag#v}" <<<"$recent"; then
      problem "README.md links $name of $tag; link the newest release's files"
    elif [[ $name == *[0-9].[0-9]* && $name != *-"${tag#v}"[-.]* ]]; then
      problem "README.md links $name under $tag"
    fi
  done <<<"$(grep -oE 'releases/download/v[^/ )"]+/[^ )">]+' README.md | sed 's|^releases/download/||')"
fi

if [ -n "$base" ]; then
  before=$(git show "$base:CHANGELOG.md")
  if [ -n "$newest" ] && ! grep -qF "## [$newest]" <<<"$before"; then
    while IFS= read -r line; do
      if [ -n "$line" ]; then problem "$newest: no pull request link in: $line"; fi
    done <<<"$(section "## [$newest]" | unlinked)"
  fi

  title=${PR_TITLE:-}
  visible='^(feat|fix|perf)(\([^)]*\))?:|^[a-z]+(\([^)]*\))?!:'
  internal='^[a-z]+\((ci|release|scripts|test)\):'
  reason='^No changelog: *[^[:space:]]'
  if [[ $title =~ $visible && ! $title =~ $internal ]] &&
    git diff --quiet "$base" HEAD -- CHANGELOG.md &&
    ! grep -qE "$reason" <<<"${PR_BODY:-}"; then
    problem 'users will notice this change, so add a line under Unreleased in CHANGELOG.md.'
    echo 'If they will not, put "No changelog: <reason>" on a line of the description and run this check again.' >&2
  fi
fi

exit "$failed"
