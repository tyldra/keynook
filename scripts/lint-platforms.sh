#!/usr/bin/env bash
# Lints the workspace for each system Keynook runs on other than this one, with
# warnings as errors. Each system's code compiles on any machine, so a change
# made on one can't break the others unseen. scripts/check.sh platforms runs it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
host=$(rustc -vV | sed -n 's/^host: //p')
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-apple-darwin; do
  if [ "$target" != "$host" ]; then
    echo "lint-platforms: $target" >&2
    cargo clippy --workspace --all-targets --locked --target "$target" -- -D warnings
  fi
done
