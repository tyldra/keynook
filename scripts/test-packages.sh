#!/usr/bin/env bash
# Tests the Linux packages that scripts/linux-packages.sh made beside a Linux
# release archive with scripts/package-test.sh, all at the same time. Each line
# says which package it is about.
#
#   ./scripts/test-packages.sh <keynook-linux-<arch>.tar.gz>
#
# Needs Docker and nfpm (from PATH, or NFPM).
set -euo pipefail
[[ $# -eq 1 ]] || { echo 'Usage: test-packages.sh <keynook-linux-<arch>.tar.gz>' >&2; exit 2; }
scripts="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
archive=$1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# What each package is updated to.
newer_version=99.0.0
"$scripts/linux-packages.sh" "$archive" "$work/newer" "$newer_version" >"$work/newer.txt"
tests=()
while read -r newer; do
  extension=${newer##*-linux-"$(uname -m)".}
  ("$scripts/package-test.sh" "${archive%.tar.gz}.$extension" "$newer" "$newer_version" </dev/null 2>&1 | sed "s/^/$extension: /") &
  tests+=($!)
done <"$work/newer.txt"
failed=0
for test in "${tests[@]}"; do wait "$test" || failed=1; done
exit "$failed"
