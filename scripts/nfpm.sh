#!/usr/bin/env bash
# Downloads nfpm, which builds the Linux packages, into <dir> on a Linux CI
# runner, checks it against its SHA-256 and prints its path.
#
#   ./scripts/nfpm.sh <dir>
set -euo pipefail
# Dependabot can't update this; check goreleaser/nfpm's releases by hand.
version=2.49.0
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) asset=Linux_x86_64 sha256=2afaa5ffb5e3493402e31e7c67a5a1fb42133e3f66fc315ca0051934125561c7 ;;
  Linux-aarch64) asset=Linux_arm64 sha256=d4eee71839e92c68cbd3b101640bad32d2856fc551acae0635be9118e48c9d9c ;;
  *) echo "nfpm.sh: no nfpm for $(uname -s) $(uname -m) here" >&2; exit 1 ;;
esac
dir=$1
mkdir -p "$dir"
curl -fsSL --retry 5 --retry-all-errors -o "$dir/nfpm.tar.gz" \
  "https://github.com/goreleaser/nfpm/releases/download/v$version/nfpm_${version}_$asset.tar.gz"
echo "$sha256  $dir/nfpm.tar.gz" | sha256sum --check --quiet
tar -xzf "$dir/nfpm.tar.gz" -C "$dir" nfpm
rm "$dir/nfpm.tar.gz"
echo "$dir/nfpm"
