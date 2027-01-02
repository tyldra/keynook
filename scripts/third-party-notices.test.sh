#!/usr/bin/env bash
# Checks scripts/third-party-notices.sh with made-up crates and a stand-in for
# cargo, so it needs no Rust and no network. The shell stage of scripts/check.sh
# runs it.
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

mkdir -p "$scratch/bin" "$scratch/home/registry/src/index"
printf '#!/bin/sh\ncat "$TREE"\n' >"$scratch/bin/cargo"
chmod 755 "$scratch/bin/cargo"
# crate <name> [license text]: a crate's folder, with its license file when given.
crate() {
  mkdir "$scratch/home/registry/src/index/$1-1.0.0"
  [ $# -eq 1 ] || printf '%s\n' "$2" >"$scratch/home/registry/src/index/$1-1.0.0/LICENSE"
}
crate one 'the shared text'
crate two 'the shared text'
crate three 'another text'
crate bare
crate objc2-thing

failed=0
fail() {
  echo "FAIL: third-party-notices: $*" >&2
  failed=1
}
# notices <target> <cargo tree line>...: what the script prints for them, in $said.
notices() {
  local target=$1
  shift
  printf '%s\n' 'keynook v1.0.0 (/src/crates/keynook)|Apache-2.0' "$@" >"$scratch/tree"
  said=$(TREE="$scratch/tree" PATH="$scratch/bin:$PATH" CARGO_HOME="$scratch/home" \
    scripts/third-party-notices.sh "$target" 2>&1)
}

if notices aarch64-apple-darwin 'two v1.0.0|MIT' 'one v1.0.0|MIT/Apache-2.0' 'one v1.0.0|MIT/Apache-2.0 (*)' \
  'three v1.0.0|(GPL-3.0-only OR Apache-2.0) AND Unicode-3.0' 'objc2-thing v1.0.0|MIT'; then
  [[ $said == *$'one 1.0.0 (MIT/Apache-2.0)\ntwo 1.0.0 (MIT)\n\nthe shared text\n'* ]] || fail "crates with one text don't share it: $said"
  [[ $said == *'another text'* ]] || fail "a crate's text is missing"
  [[ $said == *'Mads Marquart'* ]] || fail "a text from packaging/licenses is missing"
  [[ $said == *'The Rust Project Contributors'* ]] || fail "the Rust standard library is missing"
  [[ $said == *'The Rust standard library is itself built with other crates'* ]] || fail "the crates inside the standard library aren't named"
  [[ $said != *'musl libc'* ]] || fail "musl is listed for macOS"
  [[ $said != *'keynook 1.0.0'* ]] || fail "Keynook is listed as someone else's"
else
  fail "it refused accepted licenses: $said"
fi
notices x86_64-unknown-linux-musl 'one v1.0.0|MIT' || fail "it failed for Linux: $said"
[[ $said == *'musl libc (MIT)'* ]] || fail "musl is missing for Linux"

# What must stop a release.
for license in GPL-3.0-only 'MIT AND GPL-3.0-only' 'MIT WITH some-exception' ''; do
  if notices aarch64-apple-darwin "one v1.0.0|$license"; then fail "it accepted the license '$license'"; fi
  [[ $said == *"ACCEPTED doesn't allow"* ]] || fail "the license '$license' says: $said"
done
if notices aarch64-apple-darwin 'bare v1.0.0|MIT'; then fail "it accepted a crate without a license file"; fi
[[ $said == *'ships no license file'* ]] || fail "a crate without a license file says: $said"
if notices aarch64-apple-darwin 'absent v1.0.0|MIT'; then fail "it accepted a crate whose source is missing"; fi
if notices aarch64-apple-darwin; then fail "it accepted an empty list of crates"; fi

[ "$failed" -eq 0 ] || exit 1
echo 'third-party-notices: every case passed'
finished=yes
