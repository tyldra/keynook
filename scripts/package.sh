#!/usr/bin/env bash
# Builds a release keynook for this system and packs it for a GitHub release.
#
#   ./scripts/package.sh [output-dir] [target]    default: dist, this system
#
# Writes one archive, holding keynook (keynook.exe on Windows), LICENSE and
# THIRD-PARTY-NOTICES (scripts/third-party-notices.sh), and its .sha256, where
# <version> is what scripts/version.sh prints, and prints the archive's path.
# The names are the ones keynook update looks for:
#
#   macOS    keynook-<version>-macos.tar.gz            Apple silicon and Intel in one binary,
#                                                      signed ad hoc with the hardened runtime
#   Linux    keynook-<version>-linux-<arch>.tar.gz     static (musl), for any distribution
#   Windows  keynook-<version>-windows-<arch>.zip      the C runtime linked in
#
# <arch> is x86_64 or aarch64. target picks it on Linux and Windows, for example
# aarch64-unknown-linux-musl; the default is this machine's. The release
# workflow builds each on its own system and adds a build provenance attestation.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
out="${1:-$root/dist}"
version=$(scripts/version.sh)
host=$(rustc -vV | sed -n 's/^host: //p')
target="${2:-}"
built_in="${CARGO_TARGET_DIR:-target}"

# Windows' own tar, which writes and reads zip files; Git Bash's GNU tar does
# neither, and takes C: in a path for a remote host.
tar=tar
if [ -n "${SYSTEMROOT:-}" ] && command -v cygpath >/dev/null 2>&1; then
  tar="$(cygpath -u "$SYSTEMROOT")/System32/tar.exe"
fi

stage=$(mktemp -d)
# In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
# trap with status 0, so the script would report success. It succeeds only
# once its last line has set finished=yes.
finished=no
finish() {
  rc=$?
  rm -rf "$stage"
  [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
  exit "$rc"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

case $host in
  *-apple-darwin)
    slices=()
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    for t in "${targets[@]}"; do
      cargo build --release --locked -p keynook --target "$t" >&2
      slices+=("$built_in/$t/release/keynook")
    done
    lipo -create -output "$stage/keynook" "${slices[@]}"
    for arch in arm64 x86_64; do lipo "$stage/keynook" -verify_arch "$arch"; done
    codesign --force --sign - --options runtime --identifier com.tyldra.keynook "$stage/keynook"
    codesign --verify --strict "$stage/keynook"
    program=keynook
    name="keynook-$version-macos.tar.gz"
    ;;
  *-linux-*)
    target="${target:-${host%%-*}-unknown-linux-musl}"
    targets=("$target")
    rustup target add "$target" >&2
    cargo build --release --locked -p keynook --target "$target" >&2
    cp "$built_in/$target/release/keynook" "$stage/keynook"
    program=keynook
    name="keynook-$version-linux-${target%%-*}.tar.gz"
    ;;
  *-windows-*)
    target="${target:-${host%%-*}-pc-windows-msvc}"
    targets=("$target")
    rustup target add "$target" >&2
    # The C runtime linked in, so keynook runs without the Visual C++ redistributable.
    RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked -p keynook --target "$target" >&2
    cp "$built_in/$target/release/keynook.exe" "$stage/keynook.exe"
    program=keynook.exe
    name="keynook-$version-windows-${target%%-*}.zip"
    ;;
  *)
    echo "package.sh: no release archive for $host" >&2
    exit 1
    ;;
esac

built=$("$stage/$program" --version)
if [[ "$built" != "$version" ]]; then
  echo "package.sh: the build says $built, scripts/version.sh says $version" >&2
  exit 1
fi
cp LICENSE "$stage/LICENSE"
scripts/third-party-notices.sh "${targets[@]}" >"$stage/THIRD-PARTY-NOTICES"
files=("$program" LICENSE THIRD-PARTY-NOTICES)

mkdir -p "$out"
archive="$out/$name"
rm -f "$archive" "$archive.sha256"
case $name in
  *-macos.tar.gz)
    # No extended attributes or local owner in the archive: only the files.
    tar -C "$stage" --no-mac-metadata --uid 0 --gid 0 --uname root --gname wheel \
      -czf "$archive" "${files[@]}"
    ;;
  *.tar.gz) tar -C "$stage" --owner 0 --group 0 --numeric-owner -czf "$archive" "${files[@]}" ;;
  # Windows' tar writes a zip when the name ends in .zip, and keynook update reads it back.
  *.zip) (cd "$stage" && "$tar" -a -cf "$(cygpath -w "$archive")" "${files[@]}") ;;
esac
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$out" && sha256sum "$name" >"$name.sha256")
else
  (cd "$out" && shasum -a 256 "$name" >"$name.sha256")
fi
echo "$archive"
finished=yes
