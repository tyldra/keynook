#!/usr/bin/env bash
# Folds changelog.d/*.md into CHANGELOG.md.
#
#   scripts/changelog.sh print              the pending section, changing nothing
#   scripts/changelog.sh release <version>  writes it under a new version heading
#                                           and removes the fragments
#
# A fragment is the Markdown that goes into the section: one or more "### " headings
# from the list below, each with "- " entries. Text already under [Unreleased] is
# folded in too, so both ways of writing work while a project moves over.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

usage() { echo 'Usage: changelog.sh print | release <version>' >&2; exit 2; }
die() { echo "changelog.sh: $*" >&2; exit 1; }
mode=${1:-}
case $mode in
  print) [[ $# -eq 1 ]] || usage ;;
  release) [[ $# -eq 2 && $2 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || usage ;;
  *) usage ;;
esac

# "owner/name" on GitHub, for the pull request links.
repo=${CHANGELOG_REPO:-$(git remote get-url origin 2>/dev/null | sed -E 's#^.*github\.com[:/]##; s#\.git$##' || true)}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

shopt -s nullglob
fragments=()
for file in changelog.d/*.md; do
  [[ ${file##*/} == README.md ]] || fragments+=("$file")
done

# The squash commit that added a fragment ends in "(#123)": that is its pull request.
link_of() {
  local number
  # A shallow checkout would name its newest commit for every file.
  [[ $(git rev-parse --is-shallow-repository 2>/dev/null) == false ]] || return 0
  number=$(git log -1 --diff-filter=A --format=%s -- "$1" 2>/dev/null | sed -nE 's/.*\(#([0-9]+)\)$/\1/p')
  [[ -z $number || -z $repo ]] || printf '([#%s](https://github.com/%s/pull/%s))' "$number" "$repo" "$number"
}

# What is already under [Unreleased], then each fragment with its link.
awk '/^## \[Unreleased\]/ { take = 1; next } take && (/^## \[/ || /^\[[^]]+\]: /) { exit } take' CHANGELOG.md >"$work/all"
for file in ${fragments[@]+"${fragments[@]}"}; do
  grep -q '^### ' "$file" || die "$file has no ### heading"
  # Prose is allowed only under Action needed, and nothing above the first heading.
  awk '/^### / { seen = 1; free = ($0 == "### Action needed"); next } $0 != "" && (!seen || (!free && !/^(- |  )/)) { bad = 1 } END { exit bad }' "$file" ||
    die "$file has a line that is no heading or entry, or stands above the first heading"
  printf '\n' >>"$work/all"
  # Adds the link to each entry that names no pull request yet.
  awk -v link="$(link_of "$file")" '
    function flush() {
      if (entry == "") return
      if (link != "" && entry !~ /\[#[0-9]+\]|\(#[0-9]+\)/) {
        # Before the credits that end an entry, as the release notes write them.
        if (match(entry, /[ \n]+(reported by|with|based on #[0-9]+ by|by) @/))
          entry = substr(entry, 1, RSTART - 1) " " link substr(entry, RSTART)
        else entry = entry " " link
      }
      print entry; entry = ""
    }
    /^### / { flush(); heading = $0; print; next }
    /^- / { flush(); if (heading ~ /Action needed|Highlights/) print; else entry = $0; next }
    /^  / && entry != "" { entry = entry "\n" $0; next }
    { flush(); print }
    END { flush() }' "$file" >>"$work/all"
done

# One of each heading, in the order the release notes use. A bold summary stays on top.
awk '
  BEGIN { n = split("Action needed|Security|Highlights|Added|Changed|Deprecated|Removed|Fixed", order, "|") }
  /^### / {
    name = substr($0, 5); known = 0
    for (i = 1; i <= n; i++) if (order[i] == name) known = 1
    if (!known) { print "changelog.sh: unknown heading: " $0 > "/dev/stderr"; bad = 1; exit 1 }
    next
  }
  name == "" { if ($0 != "") top = top $0 "\n"; next }
  $0 == "" { gap[name] = 1; next }
  /^None\./ && name == "Action needed" { next }
  { if (gap[name] && body[name] != "" && !/^(- |  )/) body[name] = body[name] "\n"; gap[name] = 0; body[name] = body[name] $0 "\n" }
  END {
    if (bad) exit 1
    any = 0
    for (i = 2; i <= n; i++) if (body[order[i]] != "") any = 1
    if (!any && body["Action needed"] == "") exit 3
    if (body["Action needed"] == "") body["Action needed"] = "None. This release needs no changes from you.\n"
    if (top != "") printf "%s\n", top
    for (i = 1; i <= n; i++) if (body[order[i]] != "") printf "### %s\n\n%s\n", order[i], body[order[i]]
  }' "$work/all" >"$work/section" || { code=$?; [[ $code -eq 3 ]] && die 'there is nothing to release'; exit "$code"; }

if [[ $mode == print ]]; then
  cat "$work/section"
  exit 0
fi

version=$2
grep -qF "## [$version]" CHANGELOG.md && die "CHANGELOG.md already has $version"
if ! grep -q '^## \[Unreleased\]' CHANGELOG.md; then
  awk '!added && /^## \[/ { print "## [Unreleased]"; print ""; added = 1 } { print }' CHANGELOG.md >"$work/changelog"
  grep -q '^## \[Unreleased\]' "$work/changelog" || die 'CHANGELOG.md has no version section to start above'
  cat "$work/changelog" >CHANGELOG.md
fi
previous=$(sed -nE 's/^## \[([0-9]+\.[0-9]+\.[0-9]+)\].*/\1/p' CHANGELOG.md | head -1)
link='' pending=''
if [[ -n $repo ]]; then
  link="[$version]: https://github.com/$repo/releases/tag/v$version"
  [[ -z $previous ]] || link="[$version]: https://github.com/$repo/compare/v$previous...v$version"
  pending="[Unreleased]: https://github.com/$repo/compare/v$version...HEAD"
fi
awk -v heading="## [$version] - $(date -u +%F)" -v section="$work/section" -v link="$link" -v pending="$pending" '
  /^## \[Unreleased\]/ {
    print; print ""; print heading; print ""
    while ((getline line < section) > 0) print line
    skip = 1; next
  }
  skip && (/^## \[/ || /^\[[^]]+\]: /) { skip = 0 }
  pending != "" && /^\[Unreleased\]: / {
    print pending
    if (!linked) print link
    linked = 1; next
  }
  link != "" && !linked && /^\[[0-9][^]]*\]: / { print link; linked = 1 }
  !skip { print }
  END { if (link != "" && !linked) { print ""; print link } }
' CHANGELOG.md >"$work/changelog"
cat "$work/changelog" >CHANGELOG.md
for file in ${fragments[@]+"${fragments[@]}"}; do rm "$file"; done
echo "CHANGELOG.md has $version. Write its bold summary, read the section, then commit."
