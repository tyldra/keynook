#!/usr/bin/env bash
# Checks the changelog on every pull request, before a mistake can reach a release:
#
# - Unreleased and the newest version use the known headings, in order, none of them empty,
#   and scripts/changelog.sh can fold the files in changelog.d/.
# - The newest version passes scripts/release-notes.sh, which builds its release page. In a
#   project without that script, a new version needs a one-sentence summary in bold and
#   Action needed.
# - In the pull request that adds a version, every entry links its pull request and no file is
#   left in changelog.d/.
# - A pull request titled feat, fix, perf or with a "!" adds its entry: a file in changelog.d/,
#   or a line in CHANGELOG.md where there is no such folder. Or a line in its description says
#   why not: "No changelog: <reason>". The scopes ci, release, scripts and test are left out:
#   users don't see those.
#
#   ./scripts/changelog-check.sh [base]
#
# base is the commit to compare with; without it only the first two are checked.
# PR_TITLE and PR_BODY hold the pull request's title and description.
#
# In CI it is a job of its own that the required check needs: check out with fetch-depth 2, read
# the title and description with `gh api` so a rerun sees an edit, and pass HEAD^1 as base.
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
if [ -n "$newest" ] && [ -x scripts/release-notes.sh ]; then
  ./scripts/release-notes.sh "$newest" >/dev/null || failed=1
fi
fragments=$(find changelog.d -name '*.md' ! -name README.md 2>/dev/null || true)
if [ -n "$fragments" ]; then ./scripts/changelog.sh print >/dev/null || failed=1; fi

if [ -n "$base" ]; then
  before=$(git show "$base:CHANGELOG.md")
  if [ -n "$newest" ] && ! grep -qF "## [$newest]" <<<"$before"; then
    if [ -n "$fragments" ]; then
      problem "$newest: run scripts/changelog.sh release, these are not in it: $(paste -sd ' ' - <<<"$fragments")"
    fi
    if [ ! -x scripts/release-notes.sh ]; then
      first=$(section "## [$newest]" | sed -n '/[^[:space:]]/{p;q;}')
      [[ $first =~ ^\*\*.+\*\*$ ]] || problem "$newest: it must open with one sentence in bold, on one line, that sums it up"
      section "## [$newest]" | grep '^### Action needed$' >/dev/null ||
        problem "$newest: no \"### Action needed\" (\"None. This release needs no changes from you.\" when empty)"
    fi
    while IFS= read -r line; do
      if [ -n "$line" ]; then problem "$newest: no pull request link in: $line"; fi
    done <<<"$(section "## [$newest]" | unlinked)"
  fi

  if [ -d changelog.d ]; then
    entry=$(git diff --name-only --diff-filter=AM "$base" HEAD -- 'changelog.d/*.md' ':!changelog.d/README.md')
    where='a file in changelog.d/ (its README.md has an example)'
  else
    entry=$(git diff --name-only "$base" HEAD -- CHANGELOG.md)
    where='a line under Unreleased in CHANGELOG.md'
  fi
  title=${PR_TITLE:-}
  visible='^(feat|fix|perf)(\([^)]*\))?:|^[a-z]+(\([^)]*\))?!:'
  internal='^[a-z]+\((ci|release|scripts|test)\):'
  reason='^No changelog: *[^[:space:]]'
  if [[ $title =~ $visible && ! $title =~ $internal && -z $entry ]] &&
    ! grep -qE "$reason" <<<"${PR_BODY:-}"; then
    problem "users will notice this change, so add $where."
    echo 'If they will not, put "No changelog: <reason>" on a line of the description and run this check again.' >&2
  fi
fi

exit "$failed"
