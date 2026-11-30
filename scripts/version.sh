#!/usr/bin/env bash
# Prints Keynook's version, the workspace version in Cargo.toml, which keynook
# --version prints and release tags must match.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml")
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "version.sh: the workspace version in Cargo.toml is not MAJOR.MINOR.PATCH: '$version'" >&2
  exit 1
fi
echo "$version"
