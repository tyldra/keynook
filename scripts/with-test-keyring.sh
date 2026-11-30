#!/usr/bin/env bash
# Runs a command with a throwaway Secret Service: GNOME Keyring on a private
# D-Bus session, keeping an encrypted login keyring in a temporary folder,
# made and unlocked with a throwaway password on stdin, so nothing prompts.
# Your own keyring and session are never touched. CI runs the Linux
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
export XDG_DATA_HOME="$data"
# Encrypted, as a real login keyring is. An unencrypted one is a text file that
# GNOME Keyring reads back wrongly: a value with a backslash, such as the
# end-to-end test's, comes back empty whenever the daemon reloads the file.
# shellcheck disable=SC2016 # Expanded by the inner shell.
dbus-run-session -- sh -c 'printf %s throwaway | gnome-keyring-daemon --unlock --components=secrets >/dev/null && exec "$@"' sh "$@"
