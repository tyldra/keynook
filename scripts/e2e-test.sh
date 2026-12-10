#!/usr/bin/env bash
# Tests a release archive end to end on the system it is for, as someone who
# downloads it would use it. It unpacks the archive into a temporary folder and
# runs every command against this system's real secret store, under a
# throwaway prefix and settings folder: add, set, rename, remove, list, run
# (values, masking, exit codes), a project found from its files, need, use,
# status, scan, env-file (macOS and Linux), settings, setup with a stand-in
# home folder, the clean-up after 0.x, doctor and, where tmux (or pywinpty on
# Windows) is installed, the full-screen view.
#
# Approval asks a person, so the throwaway settings folder turns it off.
#
# On a GitHub Actions runner with KEYNOOK_E2E_REAL=1 it also runs the real
# thing in the runner's home folder, which only a throwaway machine allows: a
# 0.x setup planted there is cleaned up by the first command, then uninstall
# removes everything.
#
#   ./scripts/e2e-test.sh <archive>
#
# On Linux, run it in scripts/with-test-keyring.sh.
set -euo pipefail
if [ $# -ne 1 ]; then
  echo 'Usage: e2e-test.sh <archive>' >&2
  exit 2
fi
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version=$("$root/scripts/version.sh")
work=$(mktemp -d)
system=$(uname -s)
case $system in
  Darwin) system=macos ;;
  Linux) system=linux ;;
  MINGW* | MSYS* | CYGWIN*) system=windows ;;
esac

# Windows' own tar, which reads zip files; Git Bash's GNU tar doesn't, and takes
# C: in a path for a remote host.
if [ "$system" = windows ]; then
  "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$archive")" -C "$(cygpath -w "$work")"
  program="$work/keynook.exe"
else
  tar -xf "$archive" -C "$work"
  program="$work/keynook"
fi
[ -f "$work/LICENSE" ] || { echo "e2e: no LICENSE in $archive" >&2; exit 1; }

passed=0
skipped=()
fail() {
  echo "e2e: FAIL: $*" >&2
  exit 1
}
ok() {
  passed=$((passed + 1))
  echo "e2e: ok: $*"
}
skip() {
  skipped+=("$*")
  echo "e2e: skip: $*"
}
kn() { "$program" "$@"; }
# The program as the system names it, for Windows tools that can't run a Git Bash path.
native_program=$program
[ "$system" = windows ] && native_program=$(cygpath -w "$program")
# within <seconds> <command...>: runs it, and fails if it hasn't finished by then.
within() {
  local seconds=$1 waited=0
  shift
  # Explicitly, since a background job would otherwise read from /dev/null.
  "$@" <&0 &
  local pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$waited" -ge "$seconds" ]; then
      kill "$pid" 2>/dev/null || true
      fail "still running after ${seconds}s: $*"
    fi
    sleep 1
    waited=$((waited + 1))
  done
  wait "$pid"
}
expect_eq() { # <what> <got> <want>
  [ "$2" = "$3" ] || fail "$1: got [$2], expected [$3]"
  ok "$1"
}
expect_has() { # <what> <text> <needle>
  case $2 in *"$3"*) ok "$1" ;; *) fail "$1: [$3] not in: $2" ;; esac
}
expect_lacks() { # <what> <text> <needle>
  case $2 in *"$3"*) fail "$1: [$3] unexpectedly in: $2" ;; *) ok "$1" ;; esac
}

export KEYNOOK_CONFIG_DIR="$work/config"
export KEYNOOK_SERVICE_PREFIX="keynook-e2e-$RANDOM$RANDOM"
export KEYNOOK_NO_UPDATE_CHECK=1
names=(E2E_TRICKY E2E_UNICODE E2E_WORK E2E_RENAMED E2E_SCANNED_TOKEN E2E_MISSING_KEY)
cleanup() {
  for name in "${names[@]}"; do kn remove "$name" --yes >/dev/null 2>&1 || true; done
  for profile in dev qa; do (cd "$work/app" 2>/dev/null && kn profile "$profile" --remove --yes >/dev/null 2>&1) || true; done
  if [ -n "${tmux_socket:-}" ]; then tmux -L "$tmux_socket" kill-server >/dev/null 2>&1 || true; fi
  if [ -n "${serving:-}" ]; then kill "$serving" >/dev/null 2>&1 || true; fi
  rm -rf "$work"
}
# In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
# trap with status 0, so the script would report success. It succeeds only
# once its last line has set finished=yes.
finished=no
finish() {
  rc=$?
  cleanup
  [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
  exit "$rc"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

# Quoting that breaks naive shell output: a quote, a dollar sign, a backslash,
# a hash and spaces.
tricky="it's \"q\" \$HOME \\b #x"
unicode="ключ ✓ $version"
# value <NAME> [run options]: the value a command started by keynook run sees.
# The value a command gets. --no-mask needs a person at a terminal, so the command writes
# it to a file instead of the masked output.
value() {
  local name=$1
  shift
  rm -f "$work/value"
  kn run "$@" -- sh -c "printf %s \"\$$name\" > '$work/value'" || return
  cat "$work/value" 2>/dev/null
}

echo "e2e: $(basename "$archive") on $system, prefix $KEYNOOK_SERVICE_PREFIX"
expect_eq "--version" "$(kn --version)" "$version"

# The 0.x files a new version removes by itself, and what it keeps.
mkdir -p "$KEYNOOK_CONFIG_DIR"
printf 'E2E_OLD\n' >"$KEYNOOK_CONFIG_DIR/keys"
printf 'export X=1\n' >"$KEYNOOK_CONFIG_DIR/shell.zsh"
printf '{"clipboardSeconds": 30}\n' >"$KEYNOOK_CONFIG_DIR/preferences.json"
expect_has "list starts empty" "$(kn list 2>&1)" "No keys yet"
[ ! -e "$KEYNOOK_CONFIG_DIR/keys" ] && [ ! -e "$KEYNOOK_CONFIG_DIR/shell.zsh" ] && [ ! -e "$KEYNOOK_CONFIG_DIR/preferences.json" ] ||
  fail "the first command left 0.x files: $(ls "$KEYNOOK_CONFIG_DIR")"
ok "the first command removes what 0.x left"
expect_eq "it records the version it cleaned up for" "$(cat "$KEYNOOK_CONFIG_DIR/version")" "$version"
expect_has "it keeps the 0.x clipboard setting" "$(kn settings)" "30 seconds"

# Approval asks a person; this folder is throwaway.
printf '{"approval": false}\n' >"$KEYNOOK_CONFIG_DIR/settings.json"

# Private, so the share test below starts with no shared key; a new key is shared by default.
printf '%s' "$tricky" | kn add E2E_TRICKY --private >/dev/null 2>&1
printf '%s' "$unicode" | kn add E2E_UNICODE --private >/dev/null 2>&1
printf 'work-value-123456' | kn add E2E_WORK --private >/dev/null 2>&1
if printf 'x' | kn add E2E_TRICKY >/dev/null 2>&1; then fail "add replaced a key"; fi
ok "add won't replace a key"
expect_eq "run --key passes a value with quotes and \$" "$(value E2E_TRICKY -k E2E_TRICKY)" "$tricky"
expect_eq "run --key passes non-ASCII" "$(value E2E_UNICODE -k E2E_UNICODE)" "$unicode"
expect_eq "run masks values in output" "$(kn run -k E2E_WORK -- sh -c 'printf "v=%s" "$E2E_WORK"')" "v=<E2E_WORK>"
expect_eq "run passes on the command's exit status" "$(kn run -- sh -c 'exit 3' >/dev/null 2>&1 || echo $?)" "3"
json=$(kn list --json)
expect_has "list --json names a key" "$json" '"E2E_UNICODE"'
expect_lacks "list --json holds no value" "$json" "work-value"

# A project, found from its own files.
app="$work/app"
mkdir -p "$app"
(cd "$app" && git init -q 2>/dev/null) || mkdir -p "$app/.git"
printf 'E2E_WORK=\nE2E_MISSING_KEY=\nE2E_PORT=3000\n' >"$app/.env.example"
# In the project, and back; not a subshell, so its checks count.
cd "$app"
expect_eq "a project gets the keys its .env.example names" "$(value E2E_WORK)" "work-value-123456"
expect_eq "it doesn't get other keys" "$(value E2E_TRICKY)" ""
status=$(kn status --json)
expect_has "status --json lists what the project reads" "$status" '"E2E_WORK"'
expect_lacks "status --json holds no value" "$status" "work-value"
expect_has "status --json says the version" "$status" '"version"'
expect_has "status names a missing key" "$(kn status 2>&1)" "E2E_MISSING_KEY"
kn need E2E_UNICODE >/dev/null 2>&1
expect_eq "need adds a key to the project" "$(value E2E_UNICODE)" "$unicode"
kn need E2E_UNICODE --remove >/dev/null 2>&1
expect_eq "need --remove takes it out" "$(value E2E_UNICODE)" ""
kn use E2E_WORK E2E_TRICKY >/dev/null 2>&1
expect_eq "use fills a name from another key" "$(value E2E_WORK)" "$tricky"
kn use E2E_WORK E2E_WORK >/dev/null 2>&1
expect_eq "use with the same name goes back" "$(value E2E_WORK)" "work-value-123456"
extra=$(find "$app" -mindepth 1 -maxdepth 1 ! -name .git ! -name .env.example)
[ -z "$extra" ] || fail "Keynook wrote into the project: $extra"
ok "nothing is written into the project"

# Profiles, all without a terminal, as an agent manages them.
kn need E2E_PROFILED >/dev/null 2>&1
printf 'dev-value-1234' | kn add E2E_PROFILED --profile dev >/dev/null 2>&1 || fail "add --profile: $(printf x | kn add E2E_PROFILED --profile dev 2>&1)"
expect_eq "a profile's value goes to its commands" "$(value E2E_PROFILED --profile dev)" "dev-value-1234"
kn rename E2E_PROFILED E2E_PROFILED_NEW --profile dev >/dev/null 2>&1 || fail "rename --profile: $(kn rename E2E_PROFILED E2E_PROFILED_NEW --profile dev 2>&1)"
kn need E2E_PROFILED_NEW >/dev/null 2>&1
expect_eq "rename --profile keeps the value" "$(value E2E_PROFILED_NEW --profile dev)" "dev-value-1234"
expect_lacks "rename --profile drops the old name" "$(kn list --profile dev --json)" '"E2E_PROFILED"'
kn profile dev --rename qa >/dev/null 2>&1 || fail "profile --rename: $(kn profile dev --rename qa 2>&1)"
expect_eq "profile --rename moves the values" "$(value E2E_PROFILED_NEW --profile qa)" "dev-value-1234"
profiles=$(cd "$work" && kn profile --all --json)
expect_has "profile --all lists other projects' profiles" "$profiles" '"qa"'
expect_lacks "profile --all holds no value" "$profiles" "dev-value"
kn profile qa --remove --yes >/dev/null 2>&1
expect_has "profile --remove deletes it" "$(kn profile 2>&1)" "no profiles"
expect_has "settings --json gives every setting" "$(kn settings --json)" '"grant_minutes"'
kn need E2E_PROFILED --remove >/dev/null 2>&1
kn need E2E_PROFILED_NEW --remove >/dev/null 2>&1

printf 'E2E_SCANNED_TOKEN=scanned-value-1234\nE2E_PLAIN=1\n' >.env
kn scan --yes >/dev/null 2>&1
expect_eq "scan moves a key from .env into the store" "$(value E2E_SCANNED_TOKEN -k E2E_SCANNED_TOKEN)" "scanned-value-1234"
expect_eq "scan leaves the rest of .env" "$(cat .env)" "E2E_PLAIN=1"
rm .env

if [ "$system" != windows ]; then
  # The program itself, not the kn function, so the signal reaches it.
  "$program" env-file >/dev/null 2>&1 &
  serving=$!
  waited=0
  until [ -p .env ]; do
    sleep 0.2
    waited=$((waited + 1))
    [ "$waited" -lt 50 ] || fail "env-file made no pipe"
  done
  expect_has "env-file serves the project's keys" "$(within 10 cat .env)" 'E2E_WORK="work-value-123456"'
  expect_has "env-file keeps the pipe out of git" "$(cat .git/info/exclude 2>/dev/null || echo none)" "/.env"
  kill -TERM "$serving"
  wait "$serving" 2>/dev/null || true
  serving=
  [ ! -e .env ] || fail "env-file left the pipe"
  ok "env-file removes the pipe when stopped"

  # env-file on: a preview starts no service, so the server runs here by hand.
  # No prompt can show here: let the served files be read without asking.
  kn settings file-approval off >/dev/null 2>&1 || fail "settings file-approval off"
  expect_has "settings --json gives file approval" "$(kn settings --json)" '"file_approval": false'
  kn env-file on >/dev/null 2>&1 || fail "env-file on: $(kn env-file on 2>&1)"
  kn profile e2eqa --new >/dev/null 2>&1
  "$program" __serve >/dev/null 2>&1 &
  serving=$!
  waited=0
  until [ -p .env.e2eqa ] && [ -p .env ]; do
    sleep 0.2
    waited=$((waited + 1))
    [ "$waited" -lt 50 ] || fail "env-file on made no pipes"
  done
  expect_has "env-file on serves .env" "$(within 10 cat .env)" 'E2E_WORK="work-value-123456"'
  expect_has "env-file on serves each profile" "$(within 10 cat .env.e2eqa)" 'E2E_WORK="work-value-123456"'
  expect_has "status says the files are served" "$(kn status 2>&1)" ".env.e2eqa"
  expect_has "status --json lists the served files" "$(kn status --json)" '"env_files"'
  expect_has "status --profile shows that profile" "$(kn status --json --profile e2eqa)" '"profile": "e2eqa"'
  expect_has "doctor sees the files served" "$(kn doctor 2>&1)" "Serving .env files"
  kn env-file off >/dev/null 2>&1 || fail "env-file off: $(kn env-file off 2>&1)"
  [ ! -e .env.e2eqa ] && [ ! -e .env ] || fail "env-file off left a pipe"
  ok "env-file off removes the pipes"
  kill -TERM "$serving"
  wait "$serving" 2>/dev/null || true
  serving=
  kn profile e2eqa --remove --yes >/dev/null 2>&1
else
  skip "env-file (no named pipes in the Windows file system)"
fi
cd "$work"

printf 'second value' | kn set E2E_TRICKY >/dev/null 2>&1
expect_eq "set replaces the value" "$(value E2E_TRICKY -k E2E_TRICKY)" "second value"
kn rename E2E_TRICKY E2E_RENAMED >/dev/null 2>&1
expect_eq "rename keeps the value" "$(value E2E_RENAMED -k E2E_RENAMED)" "second value"
if kn run -k E2E_TRICKY -- true >/dev/null 2>&1; then fail "the old name still answers after rename"; fi
ok "the old name is gone after rename"

# Coding agents: a stand-in home folder with two of them installed.
agents="$work/agents-home"
mkdir -p "$agents/.claude" "$agents/.codex"
HOME="$agents" USERPROFILE="$agents" kn setup >/dev/null 2>&1 || fail "setup: $(HOME="$agents" kn setup 2>&1)"
[ -f "$agents/.claude/skills/keynook/SKILL.md" ] || fail "setup wrote no skill for Claude Code"
[ -f "$agents/.claude/skills/keynook/references/managing.md" ] || fail "setup wrote the skill without its references"
ok "setup writes the skill and its references for an installed agent"

if [ "$system" != windows ]; then
  # The Keychain is found through the home folder; the stand-in one links to the real one.
  if [ "$system" = macos ] && [ ! -e "$agents/Library/Keychains" ]; then
    mkdir -p "$agents/Library"
    ln -s "$HOME/Library/Keychains" "$agents/Library/Keychains"
  fi
  : >"$agents/.zshrc"
  HOME="$agents" SHELL=/bin/zsh kn share E2E_RENAMED >/dev/null 2>&1 || fail "share: $(HOME="$agents" SHELL=/bin/zsh kn share E2E_RENAMED 2>&1)"
  expect_has "share adds the block to the startup file" "$(cat "$agents/.zshrc")" "keynook shared keys"
  expect_has "a new shell gets a shared key" "$(HOME="$agents" kn __shared zsh)" "export E2E_RENAMED="
  HOME="$agents" SHELL=/bin/zsh kn unshare E2E_RENAMED >/dev/null 2>&1 || fail "unshare"
  expect_lacks "unsharing the last key removes the block" "$(cat "$agents/.zshrc")" "keynook shared keys"
  # A project whose shells load its keys keeps the block until uninstall.
  mkdir -p "$work/shell-project"
  (cd "$work/shell-project" && HOME="$agents" SHELL=/bin/zsh kn shell on >/dev/null 2>&1) || fail "shell on: $(cd "$work/shell-project" && HOME="$agents" SHELL=/bin/zsh kn shell on 2>&1)"
  expect_has "shell on adds the hook to the block" "$(cat "$agents/.zshrc")" "__keynook_here"
fi
[ ! -e "$agents/.cursor" ] || fail "setup made a folder for an agent that isn't installed"
ok "setup makes nothing for agents that aren't installed"

case $system in
  macos) store=Keychain ;;
  linux) store="Secret Service" ;;
  windows) store="Credential Manager" ;;
esac
expect_has "doctor checks the secret store" "$(kn doctor 2>&1 || true)" "$store"

if command -v tmux >/dev/null && [ "$system" != windows ]; then
  tmux_socket="keynook-e2e-$$"
  tmux -L "$tmux_socket" new-session -d -s e2e -x 100 -y 30 \
    env KEYNOOK_CONFIG_DIR="$KEYNOOK_CONFIG_DIR" KEYNOOK_SERVICE_PREFIX="$KEYNOOK_SERVICE_PREFIX" \
    KEYNOOK_NO_UPDATE_CHECK=1 TERM=xterm-256color "$program" ui
  screen() { sleep 1.5; tmux -L "$tmux_socket" capture-pane -p -t e2e; }
  shown=$(screen)
  expect_has "the first open greets in a panel" "$shown" "Welcome to Keynook"
  tmux -L "$tmux_socket" send-keys -t e2e Escape
  shown=$(screen)
  expect_lacks "escape closes the welcome" "$shown" "Welcome to Keynook"
  expect_has "the full-screen view lists the keys" "$shown" "E2E_RENAMED"
  expect_lacks "it opens with values hidden" "$shown" "second value"
  tmux -L "$tmux_socket" send-keys -t e2e '?'
  expect_has "? shows every key it takes" "$(screen)" "rename"
  tmux -L "$tmux_socket" send-keys -t e2e q
  sleep 1
  if tmux -L "$tmux_socket" has-session -t e2e 2>/dev/null; then fail "q didn't quit the full-screen view"; fi
  ok "q quits the full-screen view"
elif [ "$system" = windows ] && python -c 'import winpty' 2>/dev/null; then
  # ConPTY, driven through pywinpty, in place of tmux.
  status=0
  out=$(within 90 python "$root/scripts/e2e-ui-windows.py" "$native_program" E2E_RENAMED "second value" 2>&1) || status=$?
  while IFS= read -r line; do
    case $line in
      "ok: "*) ok "${line#ok: }" ;;
      *) echo "$line" ;;
    esac
  done <<<"$out"
  [ "$status" -eq 0 ] || fail "the full-screen view on Windows"
else
  skip "the full-screen view needs tmux (pywinpty on Windows) to drive it"
fi

# A preview copy's uninstall: its keys, its folder and the skill it wrote; never the program.
expect_has "uninstall without a terminal asks for one, for the backup" "$(kn uninstall --yes 2>&1)" "backup"
uhome=$HOME
[ "$system" = windows ] || uhome=$agents
HOME="$uhome" SHELL=/bin/zsh kn uninstall --yes --no-backup >/dev/null 2>&1 || fail "uninstall: $(HOME="$uhome" kn uninstall --yes --no-backup 2>&1)"
if [ "$system" != windows ]; then
  expect_lacks "uninstall removes the block a project's shells kept" "$(cat "$agents/.zshrc")" "keynook"
fi
[ ! -e "$KEYNOOK_CONFIG_DIR" ] || fail "uninstall left $KEYNOOK_CONFIG_DIR"
ok "uninstall removes Keynook's folder"
[ ! -e "$agents/.claude/skills/keynook" ] || fail "uninstall left the skill"
ok "uninstall removes the skill"
[ -x "$program" ] || fail "a preview's uninstall deleted the program"
ok "a preview's uninstall leaves the program"
expect_has "uninstall deletes the keys" "$(kn list 2>&1)" "No keys yet"

# The real thing uses Keynook's real prefix: on a person's computer, its uninstall would
# delete their keys. So it runs only on a GitHub Actions runner, which is thrown away.
if [ "${CI:-}" = true ] && [ "${GITHUB_ACTIONS:-}" = true ] && [ "${KEYNOOK_E2E_REAL:-}" = 1 ]; then
  echo "e2e: the real thing, in this runner's home folder"
  home=$HOME
  mkdir -p "$work/bin"
  bin="$work/bin/$(basename "$program")"
  cp "$program" "$bin"
  unset KEYNOOK_CONFIG_DIR KEYNOOK_SERVICE_PREFIX XDG_CONFIG_HOME
  case $system in
    macos) startup="$home/.zshrc"; config="$home/.config/keynook" ;;
    linux) startup="$home/.bashrc"; config="$home/.config/keynook" ;;
    windows)
      config="$(cygpath -u "$APPDATA")/keynook"
      startup="$(cygpath -u "$USERPROFILE")/Documents/PowerShell/Microsoft.PowerShell_profile.ps1"
      ;;
  esac
  real() { within 60 "$bin" "$@"; }
  # In a pseudo-terminal, as a person runs it: without one, uninstalling asks the system
  # prompt, which nobody answers on a runner.
  real_at_terminal() {
    case $system in
      macos) within 60 script -q /dev/null "$bin" "$@" ;;
      linux) within 60 script -qec "$(printf '%q ' "$bin" "$@")" /dev/null ;;
      windows)
        within 60 python -c '
import sys, time
from winpty import PtyProcess
process = PtyProcess.spawn(sys.argv[1:])
while process.isalive():
    try:
        process.read(4096)
    except EOFError:
        break
while process.isalive():
    time.sleep(0.1)
sys.exit(process.exitstatus or 0)
' "$(cygpath -w "$bin")" "$@"
        ;;
    esac
  }
  # What a 0.x setup left: the startup block, the login item and its files.
  mkdir -p "$(dirname "$startup")" "$config"
  printf 'echo before\n# >>> keynook >>>\nsource keynook\n# <<< keynook <<<\necho after\n' >>"$startup"
  printf 'E2E_REAL\n' >"$config/keys"
  login_item=
  case $system in
    macos)
      mkdir -p "$home/Library/LaunchAgents"
      login_item="$home/Library/LaunchAgents/keynook.publish.plist"
      printf '<?xml version="1.0"?><plist version="1.0"><dict></dict></plist>\n' >"$login_item"
      ;;
    linux)
      mkdir -p "$home/.config/autostart"
      login_item="$home/.config/autostart/keynook-publish.desktop"
      printf '[Desktop Entry]\nType=Application\nExec=true\n' >"$login_item"
      ;;
  esac
  real list >/dev/null 2>&1 || fail "the first command failed: $(real list 2>&1 || true)"
  got=$(cat "$startup")
  expect_lacks "the first command removes the 0.x startup block" "$got" ">>> keynook >>>"
  expect_has "and keeps the rest of the startup file" "$got" "echo after"
  if [ -n "$login_item" ]; then
    [ ! -e "$login_item" ] || fail "the first command left the 0.x login item"
    ok "the first command removes the 0.x login item"
  fi
  [ ! -e "$config/keys" ] || fail "the first command left 0.x files"
  ok "the first command removes the 0.x files"
  printf 'real-value' | real add E2E_REAL >/dev/null 2>&1 || fail "add failed"
  names+=(E2E_REAL)
  real_at_terminal uninstall --yes --no-backup >/dev/null 2>&1 || fail "uninstall failed: $(real_at_terminal uninstall --yes --no-backup 2>&1 || true)"
  [ ! -e "$bin" ] || fail "uninstall left the program"
  ok "uninstall removes the program"
  [ ! -e "$config" ] || fail "uninstall left $config"
  ok "uninstall removes Keynook's folder"
  case $system in
    macos) if security find-generic-password -s keynook.E2E_REAL >/dev/null 2>&1; then fail "uninstall left the Keychain item"; fi ;;
    # cmdkey repeats the name in its "none found" answer, so only a Target line counts.
    windows) if grep -qi 'Target:.*keynook\.E2E_REAL' <<<"$(cmdkey.exe //list:keynook.E2E_REAL 2>&1)"; then fail "uninstall left the credential"; fi ;;
    linux) ;;
  esac
  ok "uninstall removes the stored key"
fi

summary="e2e: $(basename "$archive"): $passed checks passed"
for reason in ${skipped[@]+"${skipped[@]}"}; do summary+="; skipped: $reason"; done
echo "$summary"
finished=yes
