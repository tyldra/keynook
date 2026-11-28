#!/usr/bin/env bash
# Checks scripts/ci-scope.sh against paths and the areas or tests they must
# select. Add a case for every entry you add to one of its lists. The shell
# stage of scripts/check.sh runs it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

failed=0
# expect <classify|select> <expected output line> <path>...
expect() {
  local mode=$1 want=$2 got
  shift 2
  got=$(scripts/ci-scope.sh "$mode" "$@" 2>/dev/null) || true
  if ! printf '%s\n' "$got" | grep -Fxq -- "$want"; then
    printf 'FAIL: %s %s: expected %s, got:\n%s\n' "$mode" "$*" "$want" "$got" >&2
    failed=1
  fi
}

# Docs only: no job and no test.
expect classify full=false README.md docs/guide.md .github/ISSUE_TEMPLATE/bug_report.yml
expect classify full=false .github/VOUCHED.td .github/labeler.yml .github/MAINTAINERS
expect classify code=false README.md docs/guide.md
expect select tests=none README.md
# The CI wiring runs everything.
expect classify full=true .github/workflows/ci.yml
expect classify full=true scripts/ci-scope.sh
expect classify full=true .github/actions/select-xcode/action.yml
expect select tests=all scripts/check.sh
# A path no list names runs everything, never nothing.
expect classify full=true unlisted/file.txt
expect select tests=all unlisted/file.txt
# Shell scripts and other workflows get their linters, not the tests.
expect classify shell=true scripts/release.sh
expect classify workflows=true .github/workflows/release.yml
expect select tests=none .github/workflows/release.yml
# zizmor checks the Dependabot settings too.
expect classify workflows=true .github/dependabot.yml
expect select tests=none .github/dependabot.yml

# This project's lists: source, tests and the manifest are code; the manifest,
# the lockfile and the shared test fakes run every test; the install script is
# shell only.
expect classify code=true Sources/KeynookCore/Vault.swift
expect classify code=true Tests/KeynookCoreTests/VaultTests.swift
expect classify code=true Package.swift
expect classify code=true Package.resolved
expect classify full=false Sources/keynook/Keynook.swift
expect select tests=all Sources/keynook/Keynook.swift
expect select tests=all Package.resolved
expect select tests=all Tests/KeynookCoreTests/Fakes.swift
expect classify code=false scripts/install.sh
expect classify shell=true scripts/install.sh
expect select tests=none scripts/install.sh
# The cask's sources run the Homebrew checks; the release scripts are shell only.
expect classify cask=true scripts/cask.sh
expect classify cask=true scripts/check-cask.sh
expect classify cask=true scripts/version.sh
expect classify cask=true Sources/keynook/Keynook.swift
expect classify cask=false Sources/KeynookCore/Vault.swift
expect classify cask=false README.md
expect classify cask=false scripts/package.sh
expect classify shell=true scripts/package.sh
expect classify full=false scripts/release-notes.sh
expect select tests=none scripts/cask.sh

if [ "$failed" -eq 0 ]; then echo 'ci-scope: every case passed'; fi
exit "$failed"
