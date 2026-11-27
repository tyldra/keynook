#!/bin/sh
# Builds keynook in release mode and copies it to ~/.local/bin, or to the folder given.
#
#   ./scripts/install.sh [folder]
set -eu
cd "$(dirname "$0")/.."
folder="${1:-$HOME/.local/bin}"
swift build -c release --product keynook
products="$(swift build -c release --product keynook --show-bin-path)"
mkdir -p "$folder"
install -m 755 "$products/keynook" "$folder/keynook"
echo "Installed $folder/keynook"
