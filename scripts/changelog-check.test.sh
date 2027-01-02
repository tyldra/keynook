#!/usr/bin/env bash
# Checks what scripts/changelog-check.sh accepts and refuses, in a throwaway repository, and
# then this repository's own CHANGELOG.md.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/changelog-check-test.XXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/scripts"
cp scripts/changelog-check.sh scripts/changelog.sh "$work/scripts/"
# release-notes.sh has its own rules; here it only has to be asked, and heard.
printf '#!/bin/sh\n[ ! -e refuse ]\n' >"$work/scripts/release-notes.sh"
chmod +x "$work/scripts/release-notes.sh"

git_() {
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -C "$work" \
    -c user.name=test -c user.email=test@example.invalid "$@"
}
# changelog <unreleased> [newest version's section]
changelog() {
  printf '# Changelog\n\n## [Unreleased]\n\n%b\n%b\n## [1.0.0] - 2026-01-01\n\n### Added\n\n- The first.\n' \
    "$1" "${2:-}" >"$work/CHANGELOG.md"
}
failures=0
# expect <pass|text of the error> <what> [title] [description]
expect() {
  local said code=0
  git_ commit --quiet --allow-empty -am "$2"
  said=$(PR_TITLE="${3:-}" PR_BODY="${4:-}" "$work/scripts/changelog-check.sh" "$base" 2>&1) || code=$?
  if [ "$1" = pass ] && [ "$code" = 0 ]; then return; fi
  if [ "$1" != pass ] && [ "$code" = 1 ] && [[ $said == *"$1"* ]]; then return; fi
  echo "changelog-check.test: $2: expected '$1', got exit $code: $said" >&2
  failures=$((failures + 1))
}

link='([#7](https://github.com/o/r/pull/7))'
git_ init --quiet
changelog ''
git_ add .
git_ commit --quiet -m base
base=$(git_ rev-parse HEAD)

expect pass 'a change nobody sees' 'docs: say it better'
expect pass 'a fix of the checks' 'fix(ci): retry'
expect 'add a line under Unreleased' 'a fix without a line' 'fix(app): keep the window'
expect 'add a line under Unreleased' 'a breaking change without a line' 'refactor(cli)!: drop a flag'
expect 'add a line under Unreleased' 'a breaking change in the scripts' 'fix(release)!: rename the downloads'
expect 'add a line under Unreleased' 'an empty reason' 'feat: x' 'No changelog:  '
expect pass 'a reason' 'feat: x' $'Text.\n\nNo changelog: it is off in every build.'
changelog "### Fixed\n\n- It stays.\n"
expect pass 'a fix with its line' 'fix(app): keep the window'
changelog "### Improved\n\n- It stays.\n"
expect 'not one of its headings' 'an unknown heading'
changelog "### Fixed\n\n- It stays.\n\n### Added\n\n- New.\n"
expect 'comes too late' 'headings out of order'
changelog "### Fixed\n\n- It stays.\n\n### Fixed\n\n- New.\n"
expect 'is there twice' 'a heading twice'
changelog "### Added\n\n### Fixed\n\n- It stays.\n"
expect '"### Added" is empty' 'an empty heading'
changelog '' "## [1.1.0] - 2026-02-01\n\n**It stays.**\n\n### Action needed\n\n- Restart it.\n\n### Fixed\n\n- It\n  stays.\n  $link\n"
expect pass 'a release with links' 'chore: release 1.1.0'
changelog '' "## [1.1.0] - 2026-02-01\n\n### Fixed\n\n- It stays. $link\n- It goes.\n"
expect 'no pull request link in: - It goes.' 'a release with an entry that has no link' 'chore: release 1.1.0'
touch "$work/refuse"
changelog ''
said=0
"$work/scripts/changelog-check.sh" >/dev/null 2>&1 || said=$?
if [ "$said" != 1 ]; then
  echo 'changelog-check.test: it passed although release-notes.sh refused' >&2
  failures=$((failures + 1))
fi

# Without release-notes.sh, the summary and Action needed are checked here.
git_ rm --quiet scripts/release-notes.sh
rm "$work/refuse"
changelog '' "## [1.1.0] - 2026-02-01\n\n### Action needed\n\nNone.\n\n### Fixed\n\n- It stays. $link\n"
expect 'must open with one sentence in bold' 'a release without a summary' 'chore: release 1.1.0'
changelog '' "## [1.1.0] - 2026-02-01\n\n**It stays.**\n\n### Fixed\n\n- It stays. $link\n"
expect 'no "### Action needed"' 'a release without Action needed' 'chore: release 1.1.0'

# With changelog.d/, the entry is a file there.
mkdir "$work/changelog.d"
echo 'How to add one.' >"$work/changelog.d/README.md"
git_ add changelog.d
changelog "### Fixed\n\n- It stays.\n"
expect 'add a file in changelog.d/' 'a line in the wrong place' 'fix(app): keep the window'
changelog ''
printf '### Fixed\n\n- It stays.\n' >"$work/changelog.d/window.md"
git_ add changelog.d
expect pass 'a fix with its file' 'fix(app): keep the window'
changelog '' "## [1.1.0] - 2026-02-01\n\n**It stays.**\n\n### Action needed\n\nNone.\n\n### Fixed\n\n- It stays. $link\n"
expect 'these are not in it: changelog.d/window.md' 'a release that left a file' 'chore: release 1.1.0'
changelog ''
printf '### Improved\n\n- It stays.\n' >"$work/changelog.d/window.md"
expect 'unknown heading' 'a file with an unknown heading' 'fix(app): keep the window'

scripts/changelog-check.sh || failures=$((failures + 1))
if [ "$failures" -gt 0 ]; then exit 1; fi
echo 'changelog-check.test: all cases pass'
