#!/usr/bin/env bash
# Tests install.sh as people run it, with a macOS or Linux release archive:
# it installs the archive's keynook and its receipt, replaces it when run again,
# and changes nothing when the download doesn't match its checksum or another
# copy is already installed. Then it offers that copy a newer release that isn't
# signed for updates, which it must refuse (crates/keynook/tests/update.rs has
# the updates that succeed). It works in a temporary home folder and runs only
# keynook --version and keynook update there, with a stand-in for curl, so it is
# safe anywhere. On Linux with Docker it also runs in Alpine, whose shell and
# tools are BusyBox's. (The Windows script's test is in e2e-installers.ps1;
# keynook uninstall of such a copy is in e2e-test.sh.)
#
#   ./scripts/e2e-install-script.sh <archive>
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 1 ]] || { echo 'Usage: e2e-install-script.sh <archive>' >&2; exit 2; }
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
name=$(basename "$archive")
[[ $name =~ ^keynook-([0-9]+\.[0-9]+\.[0-9]+)-(macos|linux-x86_64|linux-aarch64)\.tar\.gz$ ]] || {
  echo "e2e-install-script.sh: not a macOS or Linux release archive: $1" >&2
  exit 2
}
version=${BASH_REMATCH[1]}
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
fail() { echo "e2e-install-script: FAIL: $*" >&2; exit 1; }
ok() { echo "e2e-install-script: ok: $*"; }
sha=$(if command -v sha256sum >/dev/null 2>&1; then sha256sum "$archive"; else shasum -a 256 "$archive"; fi | cut -d' ' -f1)
wrong=$(printf '%064d' 0)
mkdir -p "$work/served"
cp "$archive" "$work/served/"
"$root/scripts/install-scripts.sh" "$version" "$sha" "$sha" "$sha" "$sha" "$sha" "$work/right" "file://$work/served"
"$root/scripts/install-scripts.sh" "$version" "$wrong" "$wrong" "$wrong" "$wrong" "$wrong" "$work/wrong" "file://$work/served"
run() { env -i HOME="$work/home" TMPDIR="$work" PATH="$2" sh <"$work/$1/install.sh" 2>&1; }
mkdir "$work/home"
system=/usr/bin:/bin:/usr/sbin:/sbin
program="$work/home/.local/bin/keynook"
receipt="$work/home/.config/keynook/script-install"

if said=$(run wrong "$system"); then fail "it accepted a wrong checksum"; fi
[[ $said == *"doesn't match its checksum"* ]] || fail "a wrong checksum says: $said"
[[ ! -e $program && ! -e $receipt ]] || fail "a wrong checksum installed keynook"
ok "refuses a download that doesn't match its checksum"

said=$(run right "$system") || fail "$said"
[[ $("$program" --version) == "$version" ]] || fail "it installed $("$program" --version), not $version"
[[ $said == *"Installed $program."* ]] || fail "it doesn't say where keynook is: $said"
[[ $said == *"Add $(dirname "$program") to your PATH"* ]] || fail "it doesn't say to add the folder to PATH: $said"
real=$(cd "$work/home/.local/bin" && pwd -P)/keynook
[[ $(cat "$receipt") == "$real" ]] || fail "the receipt says $(cat "$receipt"), not $real"
ok "installs keynook $version and its receipt"
said=$(run right "$work/home/.local/bin:$system") || fail "again: $said"
[[ $said == *"keynook run -- <command>"* && $said != *"to your PATH"* ]] || fail "with the folder on PATH it says: $said"
[[ $(ls -A "$work/home/.local/bin") == keynook ]] || fail "it left other files: $(ls -A "$work/home/.local/bin")"
ok "replaces its own copy"

# Even with the test key of a debug build: this is a release build.
mkdir "$work/stand-in"
case $name in
  *macos*) newer=keynook-99.0.0-macos.tar.gz ;;
  *x86_64*) newer=keynook-99.0.0-linux-x86_64.tar.gz ;;
  *) newer=keynook-99.0.0-linux-aarch64.tar.gz ;;
esac
cat >"$work/stand-in/curl" <<CURL
#!/bin/sh
echo '{"tag_name":"v99.0.0","items":[],"assets":[{"name":"$newer","browser_download_url":"https://github.com/a"}]}'
CURL
chmod 755 "$work/stand-in/curl"
before=$(cksum <"$program")
if said=$(env -i HOME="$work/home" KEYNOOK_SERVICE_PREFIX=keynook-e2e-install KEYNOOK_TEST_FEED_KEY=AAAA \
  PATH="$work/stand-in:$system" "$program" update 2>&1); then fail "it installed an unsigned release: $said"; fi
[[ $said == *"haven't signed it for updates yet"* ]] || fail "an unsigned release says: $said"
[[ $(cksum <"$program") == "$before" ]] || fail "an unsigned release replaced keynook"
[[ $(ls -A "$work/home/.local/bin") == keynook ]] || fail "update left other files: $(ls -A "$work/home/.local/bin")"
if grep -q KEYNOOK_TEST_FEED_KEY < <(strings "$program" 2>/dev/null); then fail "a release build takes the test key"; fi
ok "refuses a release that isn't signed for updates"

mkdir "$work/elsewhere"
mv "$program" "$work/elsewhere/keynook"
if said=$(run right "$work/elsewhere:$system"); then fail "it installed a second copy"; fi
[[ $said == *"already installed, at $work/elsewhere/keynook"* ]] || fail "another copy says: $said"
[[ ! -e $program ]] || fail "it installed a second copy"
ok "leaves another copy alone"

if [[ $name == *linux* ]] && command -v docker >/dev/null 2>&1; then
  "$root/scripts/install-scripts.sh" "$version" "$sha" "$sha" "$sha" "$sha" "$sha" "$work/alpine" file:///served
  got=$(docker run --rm -v "$work/served:/served:ro" -v "$work/alpine:/scripts:ro" alpine:3.24 \
    sh -c 'apk add -q curl && sh </scripts/install.sh >/dev/null && ~/.local/bin/keynook --version')
  [[ $got == "$version" ]] || fail "in Alpine it installed: $got"
  ok "installs keynook $version in Alpine"
fi
finished=yes
