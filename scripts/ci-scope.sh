#!/usr/bin/env bash
# Decides what CI checks for a change, from the files it touches. CI's
# "changes" job runs it; run it yourself to see what CI will run for a branch:
#
#   scripts/ci-scope.sh areas <base> [head]   the jobs it needs, as GITHUB_OUTPUT lines:
#                                             full, code, macos, windows, installers,
#                                             formula, shell, workflows
#   scripts/ci-scope.sh tests <base> [head]   the tests it reaches, as one line:
#                                             tests=all, tests=none or tests=<name>...
#   scripts/ci-scope.sh classify <path>...    the areas for paths, without git
#   scripts/ci-scope.sh select <path>...      the tests for paths, without git
#
# Changes are counted from where the branch left <base> (the merge base) when
# history allows. Without [head], the working tree is compared, new files
# included. An empty, all-zero or unknown <base> means "check everything". So does a path that no
# list below names: add it to a list rather than let it skip checks.
# scripts/ci-scope.test.sh holds the cases; add one with every list entry.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

usage() {
  sed -n '2,/^set -euo pipefail$/p' "${BASH_SOURCE[0]}" | sed -e '$d' -e 's/^# \{0,1\}//' >&2
}

# The CI wiring itself: every job and every test runs.
is_full() {
  case $1 in .github/workflows/ci.yml | .github/actions/* | scripts/ci-scope.sh | scripts/check.sh) return 0 ;; esac
  return 1
}
# Source code and what builds it: format, lint, build and test.
is_code() {
  case $1 in crates/* | Cargo.toml | Cargo.lock | rust-toolchain.toml | scripts/lint-platforms.sh | scripts/with-test-keyring.sh | scripts/package.sh | scripts/third-party-notices.sh | scripts/e2e-test.sh | scripts/e2e-ui-windows.py) return 0 ;; esac
  is_installers "$1"
}
# Code that runs only on macOS or only on Windows, so that system's job starts
# for it. Besides these paths, a source file counts when it has code for that
# system (a cfg naming it), so new platform code needs no list entry.
is_macos() {
  case $1 in
    */macos.rs | crates/keynook-core/tests/store.rs | scripts/package.sh | scripts/e2e-test.sh | .github/actions/select-xcode/*) return 0 ;;
    scripts/third-party-notices.sh | packaging/licenses/*) return 0 ;;
    packaging/install.sh | scripts/install-scripts.sh | scripts/e2e-install-script.sh) return 0 ;;
    Cargo.toml | Cargo.lock | rust-toolchain.toml | crates/*/Cargo.toml) return 0 ;;
    crates/*.rs) has_cfg "$1" 'target_os = "macos"|cfg\((not\()?unix' ;;
    *) return 1 ;;
  esac
}
is_windows() {
  case $1 in
    */windows.rs | *.ps1 | crates/keynook-core/tests/store.rs | scripts/package.sh | scripts/e2e-test.sh | scripts/e2e-ui-windows.py) return 0 ;;
    scripts/third-party-notices.sh | packaging/licenses/*) return 0 ;;
    Cargo.toml | Cargo.lock | rust-toolchain.toml | crates/*/Cargo.toml) return 0 ;;
    crates/*.rs) has_cfg "$1" 'cfg\((not\()?windows|target_os = "windows"|cfg\(not\(unix' ;;
    *) return 1 ;;
  esac
}
# How keynook installs, updates and uninstalls: the Linux packages, the install
# scripts and Scoop, tested on Linux and Windows.
is_installers() {
  case $1 in
    packaging/* | scripts/nfpm.sh | scripts/linux-packages.sh | scripts/package-test.sh | scripts/test-packages.sh) return 0 ;;
    scripts/install-scripts.sh | scripts/e2e-install-script.sh | scripts/e2e-installers.ps1 | scripts/scoop-manifest.sh) return 0 ;;
    crates/*/src/updates.rs | crates/keynook/src/installers.rs | crates/keynook/src/lifecycle.rs) return 0 ;;
    *) return 1 ;;
  esac
}
# has_cfg <file> <pattern>: the file has a cfg matching the pattern. A deleted
# file's code is unknown, so it counts.
has_cfg() {
  [ ! -e "$1" ] || grep -Eq "$2" "$1"
}
# What every test depends on: the lockfile, the toolchain pin, build and test
# configuration, shared fixtures and helpers. A change here runs every test.
is_test_global() {
  case $1 in Cargo.toml | Cargo.lock | rust-toolchain.toml | crates/*/Cargo.toml | crates/keynook-core/src/store.rs) return 0 ;; esac
  return 1
}
# What the Homebrew formula is made from: brew style and audit.
is_formula() {
  case $1 in scripts/formula.sh | scripts/check-formula.sh | scripts/version.sh | Cargo.toml) return 0 ;; esac
  return 1
}
is_shell() {
  case $1 in *.sh | *.bash) return 0 ;; esac
  return 1
}
is_workflow() {
  case $1 in .github/workflows/* | .github/actionlint.yaml | .github/dependabot.yml) return 0 ;; esac
  return 1
}
# Files no check reads. A Markdown file that code reads, such as crate docs
# pulled in with include_str! or a docs site CI builds, goes in is_code.
is_docs() {
  case $1 in
    *.md | docs/* | LICENSE | NOTICE | .gitignore) return 0 ;;
    .github/ISSUE_TEMPLATE/* | .github/CODEOWNERS) return 0 ;;
    .github/MAINTAINERS) return 0 ;;
  esac
  return 1
}

classify() {
  local full=false code=false macos=false windows=false installers=false formula=false shell=false workflows=false file known
  for file in "$@"; do
    known=false
    if is_full "$file"; then full=true known=true; fi
    if is_code "$file" || is_test_global "$file"; then code=true known=true; fi
    if is_macos "$file"; then macos=true known=true; fi
    if is_windows "$file"; then windows=true known=true; fi
    if is_installers "$file"; then installers=true known=true; fi
    if is_formula "$file"; then formula=true known=true; fi
    if is_shell "$file"; then shell=true known=true; fi
    if is_workflow "$file"; then workflows=true known=true; fi
    if [ "$known" = false ] && ! is_docs "$file"; then
      echo "ci-scope: no list names $file, so everything is checked" >&2
      full=true
    fi
  done
  if [ "$full" = true ]; then code=true macos=true windows=true installers=true formula=true shell=true workflows=true; fi
  printf 'full=%s\ncode=%s\nmacos=%s\nwindows=%s\ninstallers=%s\nformula=%s\nshell=%s\nworkflows=%s\n' \
    "$full" "$code" "$macos" "$windows" "$installers" "$formula" "$shell" "$workflows"
}

# affected_tests <file>...: the tests that changed code files reach. The whole
# suite runs in a few seconds, less than selecting would save, so every code
# change runs every test.
affected_tests() {
  echo all
}

# The characters a test name may use. Paths come from the pull request, so a
# name with anything else, such as a shell metacharacter or a leading dash that
# a test runner would read as an option, runs every test.
SAFE_NAME='^[A-Za-z0-9_./:][A-Za-z0-9_./:-]*$'

# select_tests <path>...: "all", "none" or the names of the tests the paths reach.
select_tests() {
  local file code=() out name names=()
  for file in "$@"; do
    if is_full "$file" || is_test_global "$file"; then
      echo all
      return
    fi
    if is_code "$file"; then
      # A deleted file's dependents are unknown.
      if [ ! -e "$file" ]; then
        echo all
        return
      fi
      code+=("$file")
    elif ! is_shell "$file" && ! is_workflow "$file" && ! is_docs "$file"; then
      echo all
      return
    fi
  done
  if [ ${#code[@]} -eq 0 ]; then
    echo none
    return
  fi
  # A command substitution does not stop on errors by itself.
  if ! out=$(affected_tests "${code[@]}"); then
    echo 'ci-scope: affected_tests failed' >&2
    return 1
  fi
  while IFS= read -r name; do
    if [ -z "$name" ]; then continue; fi
    if [ "$name" = all ] || [[ ! $name =~ $SAFE_NAME ]]; then
      echo all
      return
    fi
    names+=("$name")
  done <<<"$out"
  if [ ${#names[@]} -eq 0 ]; then
    echo none
  else
    printf '%s\n' "${names[@]}" | sort -u | paste -sd ' ' -
  fi
}

# changed <base> [head]: the files that differ, or a failure when the diff is unknown.
changed() {
  local from
  # Without the merge base, commits the base branch gained would count as ours. A
  # shallow checkout may not have it; the trees are then compared directly.
  from=$(git merge-base "$1" "${2:-HEAD}" 2>/dev/null) || from=$1
  if [ -n "$2" ]; then
    git -c core.quotePath=false diff --name-only --no-renames "$from" "$2"
  else
    git -c core.quotePath=false diff --name-only --no-renames "$from" &&
      git -c core.quotePath=false ls-files --others --exclude-standard
  fi
}

mode=${1:-}
if [ $# -gt 0 ]; then shift; fi
case $mode in
  areas | tests)
    base=${1:-}
    head=${2:-}
    files=()
    if [[ -n $base && ! $base =~ ^0+$ ]] && list=$(changed "$base" "$head" 2>/dev/null); then
      while IFS= read -r file; do
        if [ -n "$file" ]; then files+=("$file"); fi
      done <<<"$list"
      echo "ci-scope: ${#files[@]} changed file(s) since ${base:0:12}" >&2
      if [ "$mode" = areas ]; then
        classify ${files[@]+"${files[@]}"}
      else
        result=$(select_tests ${files[@]+"${files[@]}"})
        echo "tests=$result"
      fi
    else
      echo 'ci-scope: the diff is unknown, so everything is checked' >&2
      if [ "$mode" = areas ]; then classify .github/workflows/ci.yml; else echo tests=all; fi
    fi
    ;;
  classify) classify "$@" ;;
  select)
    result=$(select_tests "$@")
    echo "tests=$result"
    ;;
  *)
    usage
    exit 2
    ;;
esac
