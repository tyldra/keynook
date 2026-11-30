#!/usr/bin/env bash
# Builds a universal (Apple silicon and Intel) release keynook and packs it for a
# GitHub release.
#
#   ./scripts/package.sh [output-dir]    default: dist
#
# Writes keynook-<version>-macos.tar.gz, holding keynook and LICENSE, and its
# .sha256, where <version> is what scripts/version.sh prints, and prints the
# archive's path. The binary is signed ad hoc with the hardened runtime; the
# release workflow adds a build provenance attestation for the archive.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
out="${1:-$root/dist}"
version=$(scripts/version.sh)
targets=(aarch64-apple-darwin x86_64-apple-darwin)

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
slices=()
for target in "${targets[@]}"; do
  cargo build --release --locked -p keynook --target "$target" >&2
  slices+=("target/$target/release/keynook")
done
binary="$stage/keynook-universal"
lipo -create -output "$binary" "${slices[@]}"
for arch in arm64 x86_64; do lipo "$binary" -verify_arch "$arch"; done
built=$("$binary" --version)
if [[ "$built" != "$version" ]]; then
  echo "package.sh: the build says $built, scripts/version.sh says $version" >&2
  exit 1
fi

mv "$binary" "$stage/keynook"
cp LICENSE "$stage/LICENSE"
codesign --force --sign - --options runtime --identifier com.tyldra.keynook "$stage/keynook"
codesign --verify --strict "$stage/keynook"

mkdir -p "$out"
archive="$out/keynook-$version-macos.tar.gz"
rm -f "$archive" "$archive.sha256"
# No extended attributes or local owner in the archive: only the two files.
tar -C "$stage" --no-mac-metadata --uid 0 --gid 0 --uname root --gname wheel \
  -czf "$archive" keynook LICENSE
(cd "$out" && shasum -a 256 "${archive##*/}" >"${archive##*/}.sha256")
echo "$archive"
