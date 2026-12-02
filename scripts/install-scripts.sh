#!/usr/bin/env bash
# Writes the install scripts of a Keynook release, install.sh (macOS and Linux)
# and install.ps1 (Windows), from packaging/ with its version and checksums
# filled in.
#
#   ./scripts/install-scripts.sh <version> <macos sha256> <linux-x86_64 sha256> <linux-aarch64 sha256> \
#     <windows-x86_64 sha256> <windows-aarch64 sha256> <out-dir> [base-url]
#
# Each SHA-256 is of that release archive. base-url replaces the release's
# download folder, for the end-to-end tests, which serve the archive themselves.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -lt 7 || $# -gt 8 ]]; then
  sed -n '2,/^set -euo pipefail$/p' "${BASH_SOURCE[0]}" | sed -e '$d' -e 's/^# \{0,1\}//' >&2
  exit 2
fi
version=$1
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "install-scripts.sh: bad version: $version" >&2; exit 2; }
for sha256 in "${@:2:5}"; do
  [[ $sha256 =~ ^[0-9a-f]{64}$ ]] || { echo "install-scripts.sh: bad SHA-256: $sha256" >&2; exit 2; }
done
out=$7
base=${8:-https://github.com/tyldra/keynook/releases/download/v$version}
mkdir -p "$out"
for script in install.sh install.ps1; do
  sed -e "s|@VERSION@|$version|g" -e "s|@BASE@|$base|g" \
    -e "s|@SHA256_MACOS@|$2|" -e "s|@SHA256_LINUX_X86_64@|$3|" -e "s|@SHA256_LINUX_AARCH64@|$4|" \
    -e "s|@SHA256_WINDOWS_X86_64@|$5|" -e "s|@SHA256_WINDOWS_AARCH64@|$6|" \
    "$root/packaging/$script" >"$out/$script"
  if grep -n '@[A-Z0-9_]*@' "$out/$script" >&2; then
    echo "install-scripts.sh: $script has placeholders left" >&2
    exit 1
  fi
done
