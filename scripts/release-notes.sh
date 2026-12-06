#!/usr/bin/env bash
# Prints the GitHub release notes for a version from its CHANGELOG.md section: the
# changes under reader-friendly headings, install steps, how to verify the
# download and a link to the full diff.
#
#   ./scripts/release-notes.sh <version>
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
changelog="$root/CHANGELOG.md"
repo=https://github.com/tyldra/keynook
if [[ $# -ne 1 ]]; then
  echo 'Usage: release-notes.sh <version>' >&2
  exit 2
fi
version=$1
download="$repo/releases/download/v$version/keynook-$version"

# The version's section, with Keep a Changelog's headings renamed for readers.
section=$(awk -v heading="## [$version]" '
  index($0, heading) == 1 { take = 1; next }
  take && (/^## \[/ || /^\[[^]]+\]: /) { exit }
  !take { next }
  /^### Action needed/ { print "## Action needed"; next }
  /^### Highlights/ { print "## Highlights"; next }
  /^### Added/      { print "## New features"; next }
  /^### Changed/    { print "## Changes"; next }
  /^### Deprecated/ { print "## Deprecated"; next }
  /^### Removed/    { print "## Removed"; next }
  /^### Fixed/      { print "## Bug fixes"; next }
  /^### Security/   { print "## Security"; next }
  { print }' "$changelog")
if [[ -z "${section//[[:space:]]/}" ]]; then
  echo "release-notes.sh: CHANGELOG.md has no section for $version" >&2
  exit 1
fi
# Every release says first what people must do, even when it is nothing.
if ! grep -q '^## Action needed$' <<<"$section"; then
  echo "release-notes.sh: the $version section has no '### Action needed' (write \"None. This release needs no changes from you.\" when empty)" >&2
  exit 1
fi
# The compare link at the bottom of CHANGELOG.md; the first release has none.
compare=$(sed -n "s/^\[$version\]: \(.*\/compare\/.*\)$/\1/p" "$changelog")
if [[ -n "$compare" ]]; then
  footer="**Full changelog:** [${compare##*/}]($compare)"
else
  footer="**Full history:** [commits up to v$version]($repo/commits/v$version)"
fi

# GitHub shows every line break in release notes, so wrapped paragraphs and list
# items are joined into single lines. Code blocks, tables and HTML are left as they are.
unwrap() {
  awk '
    function flush() { if (buffer != "") print buffer; buffer = "" }
    /^```/ { flush(); fence = !fence; print; next }
    fence { print; next }
    /^$/ || /^#/ || /^</ || /^\|/ { flush(); print; next }
    /^- / { flush(); buffer = $0; next }
    /^  +[^ ]/ && buffer != "" { sub(/^ +/, ""); buffer = buffer " " $0; next }
    buffer != "" { buffer = buffer " " $0; next }
    { buffer = $0 }
    END { flush() }'
}

{
printf '%s\n' "$section" | sed -e '/./,$!d' | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}'
cat <<NOTES

## Install or update

**macOS and Linux:**

\`\`\`sh
curl -fsSL $repo/releases/latest/download/install.sh | sh
\`\`\`

**Windows**, in PowerShell or the command prompt:

\`\`\`powershell
powershell -ExecutionPolicy Bypass -c "irm $repo/releases/latest/download/install.ps1 | iex"
\`\`\`

Or with Homebrew, Scoop, APT, DNF, APK or pacman; the [README]($repo#install) has the
steps for each:

\`\`\`sh
brew install tyldra/tools/keynook
\`\`\`

Already installed? Run \`keynook update\`, or \`sudo pacman -Syu\` on Arch.

To install by hand, download the archive for your system, verify it as shown below,
unpack it and put \`keynook\` (\`keynook.exe\` on Windows) in a folder on your \`PATH\`:

| System | Archive |
| --- | --- |
| macOS 15 or later, Apple silicon or Intel | [\`keynook-$version-macos.tar.gz\`]($download-macos.tar.gz) |
| Linux x86_64, any distribution | [\`keynook-$version-linux-x86_64.tar.gz\`]($download-linux-x86_64.tar.gz) |
| Linux aarch64, any distribution | [\`keynook-$version-linux-aarch64.tar.gz\`]($download-linux-aarch64.tar.gz) |
| Windows x86_64 | [\`keynook-$version-windows-x86_64.zip\`]($download-windows-x86_64.zip) |
| Windows on Arm | [\`keynook-$version-windows-aarch64.zip\`]($download-windows-aarch64.zip) |

On Linux, Keynook keeps keys in the Secret Service (GNOME Keyring or KWallet); on
Windows, in Credential Manager.

<details>
<summary>Verifying the download</summary>

<br>

Each archive has a SHA-256 checksum and a build provenance attestation from
GitHub Actions, which proves it was built by this repository's release workflow
from the tagged commit:

\`\`\`sh
shasum -a 256 -c keynook-$version-macos.tar.gz.sha256      # sha256sum -c on Linux
gh attestation verify keynook-$version-macos.tar.gz --repo tyldra/keynook
\`\`\`

On Windows, compare \`(Get-FileHash <archive>).Hash\` with the \`.sha256\` file.

The macOS binary is signed ad hoc, not with an Apple developer certificate, and is
not notarized. Homebrew checks the archive's checksum and doesn't quarantine what it
installs, so the formula's copy runs as is; a copy downloaded by hand needs
\`xattr -d com.apple.quarantine keynook\` before macOS runs it.

</details>

$footer
NOTES
} | unwrap
