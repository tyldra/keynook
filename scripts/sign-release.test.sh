#!/usr/bin/env bash
# Checks that scripts/sign-release.sh stops on a runner without its key, before
# it asks GitHub for anything. It needs no network and signs nothing. The shell
# stage of scripts/check.sh runs it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

scratch=$(mktemp -d)
# In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
# trap with status 0, so the script would report success. It succeeds only
# once its last line has set finished=yes.
finished=no
finish() {
  rc=$?
  rm -rf "$scratch"
  [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
  exit "$rc"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# A stand-in for gh that says it was called, then fails.
mkdir "$scratch/bin"
printf '#!/bin/sh\necho "gh was called"\nexit 1\n' >"$scratch/bin/gh"
chmod 755 "$scratch/bin/gh"
echo '{}' >"$scratch/app.json"

if said=$(PATH="$scratch/bin:$PATH" GITHUB_ACTIONS=true FEED_SIGNING_KEY='' \
  scripts/sign-release.sh 1.2.3 "$scratch/app.json" 2>&1); then
  echo "FAIL: sign-release: it succeeded without a key" >&2
  exit 1
fi
if [[ $said != *'FEED_SIGNING_KEY is empty'* || $said == *'gh was called'* ]]; then
  echo "FAIL: sign-release: without a key it says: $said" >&2
  exit 1
fi
echo 'sign-release: every case passed'
finished=yes
