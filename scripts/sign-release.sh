#!/usr/bin/env bash
# Signs a published Keynook release for updates: writes its version and the
# SHA-256 of each archive to feed/app.json and signs that file with the key in
# the maintainer's login Keychain (scripts/remote-config.swift).
#
#   ./scripts/sign-release.sh <version>
#
# Run it on the maintainer's Mac once the release is out, read the diff, and
# land feed/app.json and feed/app.json.sig by pull request. Until then no copy
# installs the release by itself, and a copy from the install script or by hand
# doesn't install it at all. To take a bad release back, put the previous
# version's entry back and sign again: a revert has an older "serial", which
# copies ignore.
#
# An archive counts only when it matches its published checksum and GitHub's
# attestation that this repository's release workflow built it from this tag.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 1 && $1 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'Usage: sign-release.sh <version>' >&2; exit 2; }
version=$1
repository=tyldra/keynook
# A draft can still change, and a prerelease never installs unasked.
state=$(gh release view "v$version" --repo "$repository" --json isDraft,isPrerelease --jq '[.isDraft, .isPrerelease] | @tsv')
if [[ $state != $'false\tfalse' ]]; then
  echo "sign-release: v$version is a draft or a prerelease" >&2
  exit 1
fi
work=$(mktemp -d)
# In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
# trap with status 0, so the script would report success. It succeeds only
# once its last line has set finished=yes.
finished=no
finish() {
  rc=$?
  rm -rf "$work"
  [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
  exit "$rc"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
archives=()
for platform in macos.tar.gz linux-x86_64.tar.gz linux-aarch64.tar.gz windows-x86_64.zip windows-aarch64.zip; do
  archives+=("keynook-$version-$platform")
done
for archive in "${archives[@]}"; do
  gh release download "v$version" --repo "$repository" --dir "$work" --pattern "$archive" --pattern "$archive.sha256"
  (cd "$work" && shasum -a 256 --check --quiet "$archive.sha256")
  gh attestation verify "$work/$archive" --repo "$repository" --source-ref "refs/tags/v$version" \
    --signer-workflow "$repository/.github/workflows/release.yml" >/dev/null
  echo "sign-release: $archive was built by the release workflow from v$version"
done
(cd "$work" && shasum -a 256 "${archives[@]}") |
  jq --raw-input --null-input '[inputs | split("  ") | {(.[1]): .[0]}] | add' >"$work/sha256.json"
jq --arg version "$version" --slurpfile sha256 "$work/sha256.json" \
  '{serial: 0, app: "keynook"} + . | .release = {version: $version, sha256: $sha256[0]}' "$root/feed/app.json" >"$work/app.json"
# Sign and check a copy, so a failure leaves the committed file and its
# signature as they were.
swift "$root/scripts/remote-config.swift" sign "$work/app.json"
key=$(sed -n 's/^pub const PUBLIC_KEY: &str = "\(.*\)";$/\1/p' "$root/crates/keynook-core/src/remote_config.rs")
swift "$root/scripts/remote-config.swift" verify "$work/app.json" "$key"
cp "$work/app.json" "$root/feed/app.json"
cp "$work/app.json.sig" "$root/feed/app.json.sig"
echo "sign-release: open a pull request with feed/app.json and feed/app.json.sig"
finished=yes
