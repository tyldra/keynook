#!/usr/bin/env bash
# Checks a release archive on the system it is for, as someone who downloads it
# would run it: it unpacks it into a temporary folder, checks the version, then
# adds, reads and removes a key in this system's real secret store, under a
# throwaway prefix and settings folder. Nothing outside them changes: the key
# is on demand, so no session environment, shell file or login item is
# touched. The release workflow runs it on every archive before publishing.
#
#   ./scripts/smoke-test.sh <archive>
#
# On Linux, run it in scripts/with-test-keyring.sh.
set -euo pipefail
if [ $# -ne 1 ]; then
  echo 'Usage: smoke-test.sh <archive>' >&2
  exit 2
fi
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version=$("$root/scripts/version.sh")
work=$(mktemp -d)
# Windows' own tar, which writes and reads zip files; Git Bash's GNU tar does
# neither, and takes C: in a path for a remote host.
tar=tar
if [ -n "${SYSTEMROOT:-}" ] && command -v cygpath >/dev/null 2>&1; then
  tar="$(cygpath -u "$SYSTEMROOT")/System32/tar.exe"
fi
trap 'rm -rf "$work"' EXIT

if [ "$tar" = tar ]; then
  tar -xf "$archive" -C "$work"
else
  "$tar" -xf "$(cygpath -w "$archive")" -C "$(cygpath -w "$work")"
fi
program="$work/keynook"
[ -e "$program" ] || program="$work/keynook.exe"
[ -f "$work/LICENSE" ] || { echo "smoke-test: no LICENSE in $archive" >&2; exit 1; }

fail() {
  echo "smoke-test: $*" >&2
  exit 1
}
export KEYNOOK_CONFIG_DIR="$work/config"
export KEYNOOK_SERVICE_PREFIX="keynook-smoke-$RANDOM$RANDOM"
export KEYNOOK_NO_UPDATE_CHECK=1

got=$("$program" --version)
[ "$got" = "$version" ] || fail "--version says $got, expected $version"
"$program" list 2>&1 | grep -q 'No keys yet' || fail "list doesn't start empty"
printf 'smoke-value-%s' "$version" | "$program" add SMOKE_TEST_KEY --scope on-demand >/dev/null 2>&1
trap '"$program" remove SMOKE_TEST_KEY --yes >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
value=$("$program" get SMOKE_TEST_KEY)
[ "$value" = "smoke-value-$version" ] || fail "get returned a different value"
"$program" list --json | grep -q SMOKE_TEST_KEY || fail "list --json doesn't show the key"
"$program" remove SMOKE_TEST_KEY --yes >/dev/null
"$program" list 2>&1 | grep -q 'No keys yet' || fail "the key is still listed after remove"
echo "smoke-test: $(basename "$archive") works"
