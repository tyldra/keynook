#!/bin/sh
# Builds keynook in release mode and copies it to ~/.local/bin, or to the folder given.
#
#   ./scripts/install.sh [folder]
set -eu
cd "$(dirname "$0")/.."
folder="${1:-$HOME/.local/bin}"
cargo build --release --locked -p keynook
mkdir -p "$folder"
install -m 755 target/release/keynook "$folder/keynook"
echo "Installed $folder/keynook"
