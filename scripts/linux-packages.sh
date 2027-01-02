#!/usr/bin/env bash
# Builds the Linux packages of a Keynook release from its Linux archive, with
# nfpm and packaging/nfpm.yaml.
#
#   ./scripts/linux-packages.sh <keynook-<version>-linux-<arch>.tar.gz> <out-dir> [version]
#
# Writes keynook-<version>-linux-<arch>.deb, .rpm, .apk and .pkg.tar.zst, each
# with its .sha256, and prints their paths. With a version, the packages hold a
# stand-in that only says that version, for scripts/package-test.sh, which
# updates to it. The archive's binary runs
# here to write its shell completions, so build each architecture on its own
# system. nfpm comes from PATH, or NFPM.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -lt 2 || $# -gt 3 ]]; then
  echo "Usage: linux-packages.sh <keynook-<version>-linux-<arch>.tar.gz> <out-dir> [version]" >&2
  exit 2
fi
archive=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
if [[ ! $(basename "$archive") =~ ^keynook-([0-9]+\.[0-9]+\.[0-9]+)-linux-(x86_64|aarch64)\.tar\.gz$ ]]; then
  echo "linux-packages.sh: not a Linux release archive: $archive" >&2
  exit 2
fi
version=${3:-${BASH_REMATCH[1]}}
arch=${BASH_REMATCH[2]}
case $arch in
  x86_64) nfpm_arch=amd64 ;;
  aarch64) nfpm_arch=arm64 ;;
esac
nfpm=${NFPM:-nfpm}

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$archive" -C "$stage" keynook LICENSE THIRD-PARTY-NOTICES
# A .deb keeps every license in its copyright file.
{
  cat "$stage/LICENSE"
  echo
  cat "$stage/THIRD-PARTY-NOTICES"
} >"$stage/copyright"
"$stage/keynook" completions bash >"$stage/keynook.bash"
"$stage/keynook" completions zsh >"$stage/_keynook"
"$stage/keynook" completions fish >"$stage/keynook.fish"
if [[ $# -eq 3 ]]; then
  printf '#!/bin/sh\necho %s\n' "$version" >"$stage/keynook"
fi

for packager in deb rpm apk archlinux; do
  case $packager in
    archlinux) extension=pkg.tar.zst ;;
    *) extension=$packager ;;
  esac
  package="keynook-$version-linux-$arch.$extension"
  rm -f "$out/$package" "$out/$package.sha256"
  # nfpm reads the files from the folder it runs in.
  (cd "$stage" && VERSION=$version NFPM_ARCH=$nfpm_arch \
    "$nfpm" package --config "$root/packaging/nfpm.yaml" --packager "$packager" --target "$out/$package" >&2)
  (cd "$out" && sha256sum "$package" >"$package.sha256")
  echo "$out/$package"
done
