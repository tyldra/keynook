#!/usr/bin/env bash
# Runs a command with a throwaway Secret Service: GNOME Keyring on a private
# D-Bus session, keeping an unlocked, unencrypted login keyring in a temporary
# folder. Your own keyring and session are never touched. CI runs the Linux
# tests in it, so the test against the real store (KEYNOOK_STORE_TESTS=1)
# reaches a Secret Service. Needs gnome-keyring and dbus-run-session.
#
#   scripts/with-test-keyring.sh <command> [argument...]
set -euo pipefail
if [ $# -eq 0 ]; then
  echo 'Usage: with-test-keyring.sh <command> [argument...]' >&2
  exit 2
fi
data=$(mktemp -d)
trap 'rm -rf "$data"' EXIT
mkdir -m 700 "$data/keyrings"
# An unencrypted keyring opens without a password prompt, which needs a display.
printf '[keyring]\ndisplay-name=login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n' \
  >"$data/keyrings/login.keyring"
printf login >"$data/keyrings/default"
chmod 600 "$data/keyrings/"*
export XDG_DATA_HOME="$data"
# shellcheck disable=SC2016 # Expanded by the inner shell.
dbus-run-session -- sh -c 'gnome-keyring-daemon --start --components=secrets >/dev/null && exec "$@"' sh "$@"
