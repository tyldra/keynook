#!/usr/bin/env bash
# Single quality entry point for Keynook. Developers and CI run the
# same stages, so a green local run predicts a green CI run.
#
# Usage: scripts/check.sh [--all] [--list] [stage...]
#
#   stage            Run only the named stages. Default: every stage.
#   --all            Strict mode for CI and releases: a missing tool or an
#                    unconfigured command fails the stage instead of skipping.
#   --list           Print the stages and their commands, then exit.
#   -h, --help       Show this help.
#
# Stages: format lint platforms build test shell workflows formula.
# Override a stage command with CHECK_<STAGE>_CMD, for example
# CHECK_TEST_CMD='cargo test --workspace --locked'. Set it to an empty string to disable a
# stage that does not apply to this project.
#
# CHECK_TESTS picks the tests, as scripts/ci-scope.sh prints them: unset or
# "all" runs CHECK_TEST_CMD; "none" runs CHECK_TEST_BUILD_CMD, which builds the
# tests without running them; a list of names runs CHECK_SELECTED_TEST_CMD with
# the names as its arguments, for example
# CHECK_SELECTED_TEST_CMD='vitest related --run "$@"'. With no selected-test
# command, a list of names runs every test.
#
# The commands below sit in single quotes: put a command that needs a single
# quote in a script and call that.
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

FORMAT_CMD=${CHECK_FORMAT_CMD-'cargo fmt --all --check'}
# Lint: every crate and its tests, with warnings as errors.
LINT_CMD=${CHECK_LINT_CMD-'cargo clippy --workspace --all-targets --locked -- -D warnings'}
# Each system's code compiles on any machine: lint the other systems' targets.
PLATFORMS_CMD=${CHECK_PLATFORMS_CMD-'scripts/lint-platforms.sh'}
BUILD_CMD=${CHECK_BUILD_CMD-'cargo build --release --locked'}
TEST_CMD=${CHECK_TEST_CMD-'cargo test --workspace --locked --no-fail-fast'}
TEST_BUILD_CMD=${CHECK_TEST_BUILD_CMD-'cargo test --workspace --locked --no-run'}
# ci-scope.sh selects all tests for every code change (the suite runs in a few
# seconds), so this only runs when CHECK_TESTS names tests by hand.
SELECTED_TEST_CMD=${CHECK_SELECTED_TEST_CMD-'for name in "$@"; do cargo test --workspace --locked -- "$name"; done'}
TESTS=${CHECK_TESTS:-all}

ALL_STAGES="format lint platforms build test shell workflows formula"

strict=false
stages=()
results=()
failed=0

usage() {
  sed -n '2,/^set -euo pipefail$/p' "${BASH_SOURCE[0]}" | sed -e '$d' -e 's/^# \{0,1\}//'
}

die() {
  printf 'check.sh: %s\n' "$*" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case $1 in
    --all) strict=true ;;
    --list) list_only=true ;;
    -h | --help) usage; exit 0 ;;
    -*) die "unknown option: $1 (see --help)" ;;
    *)
      case " $ALL_STAGES " in
        *" $1 "*) stages+=("$1") ;;
        *) die "unknown stage: $1 (stages: $ALL_STAGES)" ;;
      esac
      ;;
  esac
  shift
done

# CHECK_BASE reaches test commands such as --changed=, so only a full commit
# ID is accepted.
if [ -n "${CHECK_BASE-}" ] && [[ ! $CHECK_BASE =~ ^[0-9a-f]{40}$ ]]; then
  die "CHECK_BASE is not a full commit ID: $CHECK_BASE"
fi

if [ ${#stages[@]} -eq 0 ]; then
  # shellcheck disable=SC2206 # Intentional word splitting of a fixed list.
  stages=($ALL_STAGES)
fi

stage_command() {
  case $1 in
    format) printf '%s' "$FORMAT_CMD" ;;
    lint) printf '%s' "$LINT_CMD" ;;
    platforms) printf '%s' "$PLATFORMS_CMD" ;;
    build) printf '%s' "$BUILD_CMD" ;;
    test)
      case $TESTS in
        all) printf '%s' "$TEST_CMD" ;;
        none) printf '%s' "$TEST_BUILD_CMD" ;;
        *) printf '%s' "$SELECTED_TEST_CMD" ;;
      esac
      ;;
    shell) printf '%s' 'scripts/*.test.sh, shellcheck <tracked *.sh files>' ;;
    workflows) printf '%s' 'actionlint, zizmor --offline' ;;
    formula) printf '%s' 'scripts/check-formula.sh (brew style and audit, as the tap CI runs)' ;;
  esac
}

if [ "${list_only:-false}" = true ]; then
  for s in $ALL_STAGES; do
    printf '%-10s %s\n' "$s" "$(stage_command "$s")"
  done
  exit 0
fi

group_start() {
  if [ "${GITHUB_ACTIONS:-}" = true ]; then
    printf '::group::%s\n' "$1"
  else
    printf '\n==> %s\n' "$1"
  fi
}

group_end() {
  if [ "${GITHUB_ACTIONS:-}" = true ]; then printf '::endgroup::\n'; fi
}

record() {
  # record <stage> <status> [detail]
  results+=("$(printf '%-10s %-7s %s' "$1" "$2" "${3:-}")")
  if [ "$2" = FAIL ]; then failed=$((failed + 1)); fi
}

skip_or_fail() {
  # A skip is visible and named; under --all it is a failure.
  if [ "$strict" = true ]; then
    record "$1" FAIL "$2 (required by --all)"
    printf 'error: %s: %s\n' "$1" "$2" >&2
  else
    record "$1" skip "$2"
    printf 'skip: %s: %s\n' "$1" "$2"
  fi
}

run_timed() {
  # run_timed <stage> <display label> <command...>
  local stage=$1 label=$2 start=$SECONDS rc=0
  shift 2
  group_start "$stage: $label"
  "$@" || rc=$?
  group_end
  if [ "$rc" -eq 0 ]; then
    record "$stage" ok "$((SECONDS - start))s"
  else
    record "$stage" FAIL "exit status $rc after $((SECONDS - start))s"
  fi
}

run_command_stage() {
  local stage=$1 cmd tool name names=()
  cmd=$(stage_command "$stage")
  # Names but no command that takes them: run everything rather than nothing.
  if [ -z "$cmd" ] && [ "$stage" = test ] && [ "$TESTS" != all ] && [ "$TESTS" != none ]; then
    cmd=$TEST_CMD
  fi
  if [ -z "$cmd" ] && [ "$stage" = test ] && [ "$TESTS" = none ]; then
    record test ok "no test reaches this change"
    return
  fi
  if [ -z "$cmd" ]; then
    record "$stage" off "disabled by empty CHECK_$(printf '%s' "$stage" | tr '[:lower:]' '[:upper:]')_CMD"
    return
  fi
  case $cmd in
    *'{{'*) skip_or_fail "$stage" "command not configured: $cmd"; return ;;
  esac
  # The tool is the first word after any VAR=value assignments, whose values
  # may be quoted and hold spaces.
  local rest=$cmd
  local assignment="^[A-Za-z_][A-Za-z0-9_]*=(\"[^\"]*\"|'[^']*'|[^[:space:]\"'])*[[:space:]]+(.*)\$"
  while [[ $rest =~ $assignment ]]; do rest=${BASH_REMATCH[2]}; done
  read -r tool _ <<<"$rest"
  if ! command -v "$tool" >/dev/null 2>&1; then
    skip_or_fail "$stage" "missing tool: $tool"
    return
  fi
  if [ "$stage" = test ] && [ "$TESTS" != all ] && [ "$TESTS" != none ]; then
    # The names come from changed paths, so they are passed as arguments and
    # never pasted into the command.
    read -r -a names <<<"$TESTS"
    for name in "${names[@]}"; do
      # A leading dash would reach the test runner as an option.
      [[ $name =~ ^[A-Za-z0-9_./:][A-Za-z0-9_./:-]*$ ]] || die "CHECK_TESTS has an unsafe name: $name"
    done
  fi
  run_timed "$stage" "$cmd" bash -c "set -euo pipefail; $cmd" check ${names[@]+"${names[@]}"}
}

shell_files() {
  if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git ls-files -- '*.sh' '*.bash'
  else
    find . -path ./node_modules -prune -o -type f \( -name '*.sh' -o -name '*.bash' \) -print
  fi
}

run_shell_stage() {
  # The scripts' own tests need only bash and git, so they run without shellcheck too.
  local test
  for test in scripts/*.test.sh; do
    run_timed shell "$(basename "$test" .test.sh) cases" "$test"
  done
  local files=()
  while IFS= read -r f; do
    [ -n "$f" ] && files+=("$f")
  done < <(shell_files)
  if [ ${#files[@]} -eq 0 ]; then
    record shell ok "no shell scripts"
    return
  fi
  if ! command -v shellcheck >/dev/null 2>&1; then
    skip_or_fail shell "missing tool: shellcheck"
    return
  fi
  run_timed shell "shellcheck (${#files[@]} files)" shellcheck --severity=warning "${files[@]}"
}

run_workflows_stage() {
  local tool
  if [ ! -d .github/workflows ]; then
    record workflows ok "no workflows"
    return
  fi
  for tool in actionlint zizmor; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      skip_or_fail workflows "missing tool: $tool"
      return
    fi
  done
  # actionlint for syntax and expressions; zizmor for injection, permissions and pins in
  # the workflows, local composite actions and the Dependabot settings under .github.
  run_timed workflows "actionlint, zizmor" bash -c 'actionlint && zizmor --offline --min-severity low .github'
}

run_formula_stage() {
  if ! command -v brew >/dev/null 2>&1; then
    skip_or_fail formula "missing tool: brew"
    return
  fi
  run_timed formula "brew style and audit on the Homebrew formula" scripts/check-formula.sh
}

for stage in "${stages[@]}"; do
  case $stage in
    format | lint | platforms | build | test) run_command_stage "$stage" ;;
    shell) run_shell_stage ;;
    workflows) run_workflows_stage ;;
    formula) run_formula_stage ;;
  esac
done

printf '\nSummary%s\n' "$([ "$strict" = true ] && printf ' (--all)')"
for line in "${results[@]}"; do
  printf '  %s\n' "$line"
done

if [ "$failed" -gt 0 ]; then
  printf '\n%d stage(s) failed.\n' "$failed" >&2
  exit 1
fi
printf '\nAll checks passed.\n'
