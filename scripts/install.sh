#!/bin/sh
# Builds keynook in release mode and copies it to ~/.local/bin, or to the folder given.
#
#   ./scripts/install.sh [folder]
set -eu
cd "$(dirname "$0")/.."
folder="${1:-$HOME/.local/bin}"
swift build -c release --product keynook
mkdir -p "$folder"
install -m 755 .build/release/keynook "$folder/keynook"
echo "Installed $folder/keynook"
