#!/usr/bin/env bash
# Prints the licenses of the software a release's keynook contains, for the
# THIRD-PARTY-NOTICES file scripts/package.sh puts beside LICENSE in each archive.
#
#   ./scripts/third-party-notices.sh <target>...    for example x86_64-unknown-linux-musl
#
# It covers every crate Cargo.lock pins that is compiled into keynook for those
# targets, with the license files the crate ships, and the Rust standard library
# and, on Linux, musl. Crates with the same text share one copy of it. It fails
# when a crate's license isn't in ACCEPTED, or its text can't be found.
#
# The crates compiled into the standard library itself are named without their
# texts. The COPYRIGHT-library.html that comes with Rust 1.100.1 should have
# them, but lacks addr2line, adler2, miniz_oxide and object.
#
# packaging/licenses/ holds the texts no crate ships:
#   rust.txt           LICENSE-MIT in rust-lang/rust, 1.100.1
#   musl.txt           COPYRIGHT in musl 1.2.5, which Rust's musl targets link
#   objc2.txt          LICENSE-MIT.txt in madsmtm/objc2, for its crates
#   clipboard-win.txt  LICENSE in DoumanAsh/clipboard-win
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -eq 0 ]]; then
  echo 'Usage: third-party-notices.sh <target>...' >&2
  exit 2
fi
# A crate needs one of these for each part of its license. Adding one is a
# decision: some licenses ask for more than their text in the download.
ACCEPTED='MIT|Apache-2.0|BSD-3-Clause|BSL-1.0|Unicode-3.0'
licenses="$root/packaging/licenses"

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
fail() {
  echo "third-party-notices.sh: $*" >&2
  exit 1
}

# accepted <SPDX expression>: every part joined by AND offers an accepted license.
accepted() {
  local part rest="${1//\// OR } AND "
  while [[ -n $rest ]]; do
    part=${rest%% AND *}
    rest=${rest#* AND }
    part=${part//[()]/}
    # Each alternative on a line of its own, matched whole.
    grep -qxE "$ACCEPTED" <<<"${part// OR /$'\n'}" || return 1
  done
}

# add <name, version and license> <file>: files the text under its checksum.
mkdir "$work/texts" "$work/users"
add() {
  local sum
  tr -d '\r' <"$2" | sed -e 's/[[:space:]]*$//' >"$work/text"
  sum=$(cksum <"$work/text" | tr ' ' '-')
  if [[ ! -e "$work/texts/$sum" ]]; then
    cp "$work/text" "$work/texts/$sum"
    echo "$sum" >>"$work/order"
  fi
  # A crate can ship the same text under two names.
  grep -qxF -- "$1" "$work/users/$sum" 2>/dev/null || echo "$1" >>"$work/users/$sum"
}

cd "$root"
for target in "$@"; do
  # Only what ends up in the program: no build scripts, macros or tests.
  cargo tree --locked -p keynook --target "$target" -e normal,no-proc-macro --prefix none --format '{p}|{l}' >>"$work/tree"
done
# "name v1.2.3|license", with (*) after a crate already listed. Keynook's own have a path.
sed -e 's/ (\*)$//' -e '/^keynook[^|]* (/d' "$work/tree" | LC_ALL=C sort -u >"$work/crates"
[[ -s "$work/crates" ]] || fail "cargo tree lists no crates"

cargo_home=${CARGO_HOME:-$HOME/.cargo}
if command -v cygpath >/dev/null 2>&1; then cargo_home=$(cygpath -u "$cargo_home"); fi
while IFS='|' read -r crate license; do
  name=${crate%% *}
  version=${crate#* v}
  accepted "$license" || fail "$name $version has the license '$license', which ACCEPTED doesn't allow"
  folder=
  for folder in "$cargo_home"/registry/src/*/"$name-$version"; do [[ ! -d $folder ]] || break; done
  [[ -d $folder ]] || fail "the source of $name $version isn't in $cargo_home/registry/src"
  find "$folder" -maxdepth 1 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'copyright*' \
    -o -iname 'notice*' -o -iname 'unlicense*' -o -iname 'third*party*' \) | LC_ALL=C sort >"$work/files"
  if [[ ! -s "$work/files" ]]; then
    case $name in
      objc2 | objc2-*) echo "$licenses/objc2.txt" ;;
      clipboard-win) echo "$licenses/clipboard-win.txt" ;;
      *) fail "$name $version ships no license file; add its text to packaging/licenses" ;;
    esac >"$work/files"
  fi
  while IFS= read -r file; do add "$name $version ($license)" "$file"; done <"$work/files"
done <"$work/crates"
add "The Rust standard library (MIT OR Apache-2.0)" "$licenses/rust.txt"
case " $* " in *-musl\ *) add "musl libc (MIT)" "$licenses/musl.txt" ;; esac

echo "keynook contains the software below. Each list of names is followed by the license
text that came with it. Keynook's own license is in LICENSE.

The Rust standard library is itself built with other crates, which depend on the
system: addr2line, adler2, cfg-if, gimli, hashbrown, libc, memchr, miniz_oxide,
object, rustc-demangle and windows-link. Each can be used under the MIT license.
The list below doesn't include those copies; their license texts are with their
sources, at https://crates.io/crates/<name>."
while IFS= read -r sum; do
  printf '\n%s\n\n' '================================================================================'
  cat "$work/users/$sum"
  echo
  cat "$work/texts/$sum"
done <"$work/order"
finished=yes
