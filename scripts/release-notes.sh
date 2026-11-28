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
archive="keynook-$version-macos.tar.gz"

# The version's section, with Keep a Changelog's headings renamed for readers.
section=$(awk -v heading="## [$version]" '
  index($0, heading) == 1 { take = 1; next }
  take && (/^## \[/ || /^\[[^]]+\]: /) { exit }
  !take { next }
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
# The compare link at the bottom of CHANGELOG.md; the first release has none.
compare=$(sed -n "s/^\[$version\]: \(.*\/compare\/.*\)$/\1/p" "$changelog")
if [[ -n "$compare" ]]; then
  footer="**Full changelog:** [${compare##*/}]($compare)"
else
  footer="**Full history:** [commits up to v$version]($repo/commits/v$version)"
fi

# GitHub shows every line break in release notes, so wrapped paragraphs and list
# items are joined into single lines. Code blocks and HTML are left as they are.
unwrap() {
  awk '
    function flush() { if (buffer != "") print buffer; buffer = "" }
    /^```/ { flush(); fence = !fence; print; next }
    fence { print; next }
    /^$/ || /^#/ || /^</ { flush(); print; next }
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

\`\`\`sh
brew install tyldra/tools/keynook
\`\`\`

Already installed with Homebrew? Run \`brew update && brew upgrade keynook\`.
To install by hand, download [\`$archive\`]($repo/releases/download/v$version/$archive),
verify it as shown below, unpack it and put \`keynook\` in a folder on your \`PATH\`.

Requires macOS 15 or later, on Apple silicon or Intel.

<details>
<summary>Verifying the download</summary>

<br>

Each release has a SHA-256 checksum and a build provenance attestation from
GitHub Actions, which proves the archive was built by this repository's release
workflow from the tagged commit:

\`\`\`sh
shasum -a 256 -c $archive.sha256
gh attestation verify $archive --repo tyldra/keynook
\`\`\`

The binary is signed ad hoc, not with an Apple developer certificate, and is not
notarized. Homebrew checks the archive's checksum and doesn't quarantine what it
installs, so the formula's copy runs as is; a copy downloaded by hand needs
\`xattr -d com.apple.quarantine keynook\` before macOS runs it.

</details>

$footer
NOTES
} | unwrap
