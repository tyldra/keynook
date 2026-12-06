#!/usr/bin/env bash
# Runs the checks the Homebrew tap's CI runs on Formula/keynook.rb, brew style and
# brew audit (as brew test-bot --only-tap-syntax does), on the formula
# scripts/formula.sh prints for the current version. CI and the release workflow
# run it, so a release never opens a tap pull request that fails them. The tap's
# CI also installs and tests the formula, which needs the published archive.
#
#   ./scripts/check-formula.sh
#
# It writes the formula to a throwaway tap, keynook-check/formula, and removes it.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tap=keynook-check/formula
taps="$(brew --repository)/Library/Taps"
config=$(mktemp -d)
cleanup() {
  rm -rf "$taps/keynook-check" "$config"
}
# In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
# trap with status 0, so the script would report success. It succeeds only
# once its last line has set finished=yes.
finished=no
finish() {
  rc=$?
  cleanup
  [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
  exit "$rc"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# CI checks with the newest Homebrew, as the tap's CI does. Local runs use the
# installed one.
if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
  brew update --quiet
fi
export HOMEBREW_NO_AUTO_UPDATE=1
# Homebrew loads code only from trusted taps. Trust the throwaway tap in a
# private trust store, so the user's own is left alone.
export XDG_CONFIG_HOME="$config"

mkdir -p "$taps/keynook-check/homebrew-formula/Formula"
zeros=$(printf '0%.0s' {1..64})
"$root/scripts/formula.sh" "$("$root/scripts/version.sh")" "$zeros" "$zeros" "$zeros" \
  >"$taps/keynook-check/homebrew-formula/Formula/keynook.rb"
brew trust --tap "$tap" >/dev/null
brew style "$tap"
brew audit --formula --tap="$tap"
finished=yes
