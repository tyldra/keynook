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
  if ! grep -Fxq -- "$want" <<<"$got"; then
    printf 'FAIL: %s %s: expected %s, got:\n%s\n' "$mode" "$*" "$want" "$got" >&2
    failed=1
  fi
}

# Docs only: no job and no test.
expect classify full=false README.md docs/guide.md .github/ISSUE_TEMPLATE/bug_report.yml
expect classify full=false .github/MAINTAINERS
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

# This project's lists: the crates and the workspace manifest are code; the
# manifests, the lockfile, the toolchain pin and the shared in-memory fakes run
# every test; the install script is shell only.
expect classify code=true crates/keynook-core/src/mask.rs
expect classify code=true crates/keynook-tui/tests/screen.rs
expect classify code=true Cargo.toml
expect classify code=true Cargo.lock
expect classify code=true rust-toolchain.toml
expect classify full=false crates/keynook/src/main.rs
expect select tests=all crates/keynook/Cargo.toml
expect select tests=all Cargo.lock
expect select tests=all rust-toolchain.toml
expect select tests=all crates/keynook-core/src/store.rs
expect classify code=false scripts/install.sh
expect classify shell=true scripts/install.sh
expect select tests=none scripts/install.sh
# The scripts the Rust job runs are code too.
expect classify code=true scripts/lint-platforms.sh
expect classify code=true scripts/with-test-keyring.sh
# Code for one system starts that system's job: by path, or by a cfg naming it.
expect classify macos=false crates/keynook-core/src/mask.rs
expect classify windows=false crates/keynook-core/src/mask.rs
expect classify macos=true crates/keynook-core/src/platform/macos.rs
expect classify windows=false crates/keynook-core/src/platform/macos.rs
expect classify windows=true crates/keynook-core/src/platform/windows.rs
expect classify macos=false crates/keynook-core/src/platform/windows.rs
expect classify windows=true crates/keynook-core/src/shell/powershell.ps1
expect classify macos=true crates/keynook/src/envfile.rs
expect classify windows=true crates/keynook/src/envfile.rs
expect classify macos=true crates/keynook-core/tests/store.rs
expect classify windows=true crates/keynook-core/tests/store.rs
expect classify macos=true scripts/package.sh
expect classify windows=true scripts/package.sh
expect classify code=true scripts/package.sh
for path in scripts/third-party-notices.sh packaging/licenses/rust.txt; do
  expect classify code=true "$path"
  expect classify macos=true "$path"
  expect classify windows=true "$path"
  expect classify full=false "$path"
done
expect classify code=false scripts/third-party-notices.test.sh
expect classify code=true packaging/nfpm.yaml
expect classify full=false packaging/nfpm.yaml
expect classify installers=true packaging/nfpm.yaml
expect classify macos=false packaging/nfpm.yaml
expect classify macos=true packaging/install.sh
expect classify windows=true packaging/install.ps1
expect classify windows=true scripts/e2e-installers.ps1
expect classify installers=true scripts/e2e-installers.ps1
expect classify full=false scripts/e2e-installers.ps1
expect classify code=true scripts/linux-packages.sh
expect classify shell=true scripts/linux-packages.sh
expect classify installers=true scripts/package-test.sh
expect classify installers=true scripts/test-packages.sh
expect classify installers=true scripts/scoop-manifest.sh
expect classify installers=true crates/keynook/src/installers.rs
expect classify installers=true crates/keynook-core/src/updates.rs
expect classify installers=true crates/keynook/src/updates.rs
expect classify installers=false crates/keynook/src/ui.rs
expect classify installers=false scripts/package.sh
expect classify macos=true scripts/e2e-test.sh
expect classify windows=true scripts/e2e-test.sh
expect classify code=true scripts/e2e-test.sh
expect classify windows=true scripts/e2e-ui-windows.py
expect classify macos=false scripts/e2e-ui-windows.py
expect classify macos=true Cargo.lock
expect classify windows=true crates/keynook/Cargo.toml
expect classify macos=true crates/keynook/src/deleted_file.rs
expect classify macos=false README.md
expect classify macos=true .github/workflows/ci.yml
expect classify windows=true unlisted/file.txt
# The formula's sources run the Homebrew checks; the release scripts are shell only.
expect classify formula=true scripts/formula.sh
expect classify formula=true scripts/check-formula.sh
expect classify formula=true scripts/version.sh
expect classify formula=true Cargo.toml
expect classify formula=false crates/keynook-core/src/mask.rs
expect classify formula=false README.md
expect classify formula=false scripts/package.sh
expect classify shell=true scripts/package.sh
expect classify full=false scripts/release-notes.sh
expect select tests=none scripts/formula.sh

# Counted from the merge base: what the base branch gained after the branch
# left it is not the branch's change. A throwaway repository, with no user or
# system Git settings, holds a copy of the script.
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
mkdir "$scratch/scripts"
cp scripts/ci-scope.sh "$scratch/scripts/"
(
  cd "$scratch"
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
  g() { git -c user.name=ci-scope -c user.email=ci-scope@example.invalid "$@"; }
  g init -q -b main
  g add scripts && g commit -q -m base
  g switch -q -c topic && echo docs >README.md && g add README.md && g commit -q -m docs
  g switch -q main && mkdir crates && echo code >crates/lib.rs && g add crates && g commit -q -m code
) >/dev/null
got=$(GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 "$scratch/scripts/ci-scope.sh" areas main topic 2>/dev/null) || true
if ! grep -Fxq code=false <<<"$got"; then
  printf "FAIL: areas main topic counted the base branch's commits, got:\n%s\n" "$got" >&2
  failed=1
fi

if [ "$failed" -eq 0 ]; then echo 'ci-scope: every case passed'; fi
finished=yes
exit "$failed"
