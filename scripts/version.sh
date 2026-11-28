#!/usr/bin/env bash
# Prints Keynook's version, Keynook.version in Sources/keynook/Keynook.swift, which
# keynook --version prints and release tags must match.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version=$(sed -n 's/^ *static let version = "\([^"]*\)"$/\1/p' "$root/Sources/keynook/Keynook.swift")
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "version.sh: Keynook.version in Sources/keynook/Keynook.swift is not MAJOR.MINOR.PATCH: '$version'" >&2
  exit 1
fi
echo "$version"
