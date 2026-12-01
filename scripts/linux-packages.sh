#!/usr/bin/env bash
# Builds the .deb and .rpm of a Keynook release from its Linux archive, with
# nfpm and packaging/nfpm.yaml.
#
#   ./scripts/linux-packages.sh <keynook-<version>-linux-<arch>.tar.gz> <out-dir>
#
# Writes keynook-<version>-linux-<arch>.deb and .rpm, each with its .sha256,
# and prints their paths. The archive's binary runs here to write its shell
# completions, so build each architecture on its own system. nfpm comes from
# PATH, or NFPM.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 2 ]]; then
  echo "Usage: linux-packages.sh <keynook-<version>-linux-<arch>.tar.gz> <out-dir>" >&2
  exit 2
fi
archive=$1
out=$2
name=$(basename "$archive" .tar.gz)
if [[ ! $name =~ ^keynook-([0-9]+\.[0-9]+\.[0-9]+)-linux-(x86_64|aarch64)$ ]]; then
  echo "linux-packages.sh: not a Linux release archive: $archive" >&2
  exit 2
fi
version=${BASH_REMATCH[1]}
case ${BASH_REMATCH[2]} in
  x86_64) nfpm_arch=amd64 ;;
  aarch64) nfpm_arch=arm64 ;;
esac
nfpm=${NFPM:-nfpm}

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$archive" -C "$stage" keynook LICENSE
"$stage/keynook" completions bash >"$stage/keynook.bash"
"$stage/keynook" completions zsh >"$stage/_keynook"
"$stage/keynook" completions fish >"$stage/keynook.fish"

mkdir -p "$out"
for packager in deb rpm; do
  package="$name.$packager"
  rm -f "$out/$package" "$out/$package.sha256"
  mkdir -p "$out"
  # nfpm reads the files from the folder it runs in.
  (cd "$stage" && VERSION=$version NFPM_ARCH=$nfpm_arch \
    "$nfpm" package --config "$root/packaging/nfpm.yaml" --packager "$packager" --target "$out/$package" >&2)
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$out" && sha256sum "$package" >"$package.sha256")
  else
    (cd "$out" && shasum -a 256 "$package" >"$package.sha256")
  fi
  echo "$out/$package"
done
