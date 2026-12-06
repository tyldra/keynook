#!/usr/bin/env bash
# Tests a release archive end to end on the system it is for, as someone who
# downloads it would use it. It unpacks the archive into a temporary folder and
# runs every command against this system's real secret store, under a
# throwaway prefix and settings folder: add, get, list, set, scope, rename,
# remove, import, export, env in each format, run with --only and profiles,
# projects, the shell integrations (bash, zsh, PowerShell, whichever are
# installed), copy (in CI only, since it uses the clipboard), doctor and,
# where tmux is installed, the full-screen view.
# Keys go to shells or on demand only, so no session environment changes.
#
# On a GitHub Actions runner with KEYNOOK_E2E_REAL=1 it also runs the real
# thing in the runner's home folder, which only a throwaway machine allows: setup,
# the login item, a key published to apps, a new shell that loads the keys,
# then uninstall, checking that nothing is left behind.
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
# The program as the system names it, for PowerShell, which can't run a Git Bash path.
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
names=(E2E_SHELLS E2E_DEMAND E2E_PROF E2E_PROF_DEV E2E_LOOSE_DEV E2E_RENAMED E2E_IMPORTED E2E_EXPORTED)
cleanup() {
  for name in "${names[@]}"; do kn remove "$name" --yes >/dev/null 2>&1 || true; done
  if [ -n "${tmux_socket:-}" ]; then tmux -L "$tmux_socket" kill-server >/dev/null 2>&1 || true; fi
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

# Quoting that breaks naive shell or PowerShell output: a quote, a dollar sign,
# a backslash, a hash and spaces.
tricky="it's \"q\" \$HOME \\b #x"
unicode="ключ ✓ $version"

echo "e2e: $(basename "$archive") on $system, prefix $KEYNOOK_SERVICE_PREFIX"
expect_eq "--version" "$(kn --version)" "$version"
expect_has "list starts empty" "$(kn list 2>&1)" "No keys yet"

printf '%s' "$tricky" | kn add E2E_SHELLS --scope shells >/dev/null 2>&1
printf '%s' "$unicode" | kn add E2E_DEMAND --scope on-demand >/dev/null 2>&1
printf 'prof-base' | kn add E2E_PROF --scope shells >/dev/null 2>&1
printf 'prof-dev' | kn add E2E_PROF --profile dev >/dev/null 2>&1
expect_eq "get, with quotes and \$" "$(kn get E2E_SHELLS)" "$tricky"
expect_eq "get, with non-ASCII" "$(kn get E2E_DEMAND)" "$unicode"
expect_eq "add --profile dev saves NAME_DEV" "$(kn get E2E_PROF_DEV)" "prof-dev"
json=$(kn list --json)
expect_has "list --json names a key" "$json" '"E2E_DEMAND"'
expect_has "list --json gives scopes" "$json" '"on-demand"'
expect_lacks "list --json holds no value" "$json" "prof-dev"

sh_env=$(kn env)
expect_has "env includes a shells key" "$sh_env" "E2E_SHELLS"
expect_lacks "env leaves out an on-demand key" "$sh_env" "E2E_DEMAND"
expect_eq "env output evaluates in bash" "$(bash -c 'eval "$1"; printf %s "$E2E_SHELLS"' sh "$sh_env")" "$tricky"
expect_has "env --format dotenv" "$(kn env --format dotenv)" "E2E_SHELLS="
expect_has "env --format json" "$(kn env --format json)" '"E2E_SHELLS"'
expect_has "env --format powershell" "$(kn env --format powershell)" '$env:E2E_SHELLS = '

pwsh=$(command -v pwsh || command -v powershell || true)
if [ -n "$pwsh" ]; then
  got=$(kn env --format powershell | "$pwsh" -NoProfile -NonInteractive -Command '$input | Out-String | Invoke-Expression; [Console]::Out.Write($env:E2E_SHELLS)')
  expect_eq "env --format powershell evaluates in PowerShell" "$got" "$tricky"
  got=$("$pwsh" -NoProfile -NonInteractive -Command "& '$native_program' init powershell | Out-String | Invoke-Expression; [Console]::Out.Write(\$env:E2E_SHELLS)")
  expect_eq "the PowerShell integration loads the keys" "$got" "$tricky"
else
  skip "PowerShell isn't installed"
fi
expect_eq "the bash integration loads the keys" "$(bash -c 'eval "$("$1" init bash)"; printf %s "$E2E_SHELLS"' sh "$program")" "$tricky"
if command -v zsh >/dev/null; then
  # zsh loads the keys just before the first command, from its preexec hook.
  got=$(zsh -fc 'eval "$("$1" init zsh)"; for hook in $preexec_functions; do $hook; done; printf %s "$E2E_SHELLS"' sh "$program")
  expect_eq "the zsh integration loads the keys" "$got" "$tricky"
else
  skip "zsh isn't installed"
fi

expect_eq "run --only passes an on-demand key" "$(kn run --only E2E_DEMAND -- sh -c 'printf %s "$E2E_DEMAND"')" "$unicode"
expect_eq "run without --only leaves it out" "$(kn run -- sh -c 'printf %s "${E2E_DEMAND-unset}"')" "unset"
expect_eq "run passes shells keys" "$(kn run -- sh -c 'printf %s "$E2E_PROF"')" "prof-base"
expect_eq "run --profile dev fills NAME from NAME_DEV" "$(kn run --profile dev -- sh -c 'printf %s "$E2E_PROF"')" "prof-dev"
loose() { kn run --profile dev -- sh -c 'printf %s "${E2E_LOOSE-unset}"'; }
printf 'loose' | kn add E2E_LOOSE_DEV --scope shells >/dev/null 2>&1
expect_eq "a key ending in _DEV isn't in dev until you put it there" "$(loose)" "unset"
kn profiles put E2E_LOOSE_DEV dev >/dev/null 2>&1
expect_eq "profiles put makes it fill its name" "$(loose)" "loose"
kn profiles take E2E_LOOSE_DEV >/dev/null 2>&1
expect_eq "profiles take takes it out" "$(loose)" "unset"
kn profiles new e2eqa >/dev/null 2>&1
kn profiles rename e2eqa e2estage >/dev/null 2>&1
expect_has "profiles new and rename" "$(kn profiles)" "e2estage"
kn profiles delete e2estage >/dev/null 2>&1
expect_lacks "profiles delete" "$(kn profiles)" "e2estage"

kn scope E2E_SHELLS on-demand >/dev/null 2>&1
expect_lacks "scope on-demand takes a key out of env" "$(kn env)" "E2E_SHELLS"
kn scope E2E_SHELLS shells >/dev/null 2>&1
expect_has "scope shells puts it back" "$(kn env)" "E2E_SHELLS"
printf 'second value' | kn set E2E_SHELLS >/dev/null 2>&1
expect_eq "set replaces the value" "$(kn get E2E_SHELLS)" "second value"
kn rename E2E_SHELLS E2E_RENAMED >/dev/null 2>&1
expect_eq "rename keeps the value" "$(kn get E2E_RENAMED)" "second value"
if kn get E2E_SHELLS >/dev/null 2>&1; then fail "the old name still answers after rename"; fi
ok "the old name is gone after rename"

printf "E2E_IMPORTED='imported value'\n# a comment\nexport E2E_EXPORTED=x\n" >"$work/keys.env"
kn import "$work/keys.env" >/dev/null 2>&1
expect_eq "import reads a .env file" "$(kn get E2E_IMPORTED)" "imported value"
expect_eq "import reads export lines" "$(kn get E2E_EXPORTED)" "x"
kn export "$work/out.json" >/dev/null 2>&1
expect_has "export writes .json" "$(cat "$work/out.json")" '"E2E_IMPORTED": "imported value"'
kn export "$work/out.env" >/dev/null 2>&1
expect_has "export writes .env" "$(cat "$work/out.env")" "E2E_RENAMED="
if kn export "$work/out.env" >/dev/null 2>&1; then fail "export replaced a file without --force"; fi
ok "export won't replace a file without --force"
if [ "$system" != windows ]; then
  mode=$(stat -c %a "$work/out.env" 2>/dev/null || stat -f %Lp "$work/out.env")
  expect_eq "export makes the file private" "$mode" "600"
fi

prof() { kn run -- sh -c 'printf %s "$E2E_PROF"'; }
mkdir -p "$work/shop" "$work/cloned"
(
  cd "$work/shop"
  kn project init E2E_PROF --profile dev --profile prod >/dev/null 2>&1
  [ -f .keynook ] || fail "project init wrote no .keynook"
  ok "project init writes .keynook"
  expect_eq "the project fills NAME from its default profile" "$(prof)" "prof-dev"
  kn profile prod >/dev/null 2>&1
  expect_eq "a profile with no NAME_PROD key leaves NAME as it is" "$(prof)" "prof-base"
  kn profile dev >/dev/null 2>&1
  expect_eq "profile switches back" "$(prof)" "prof-dev"
  kn deny >/dev/null 2>&1
  expect_eq "deny stops the project" "$(prof)" "prof-base"
)
(
  # A .keynook that came with a clone, which nobody here has allowed.
  cd "$work/cloned"
  printf 'E2E_PROF

[dev]
' >.keynook
  expect_eq "a project isn't loaded before allow" "$(prof)" "prof-base"
  kn allow >/dev/null 2>&1
  expect_eq "allow loads it" "$(prof)" "prof-dev"
  printf 'E2E_PROF
E2E_RENAMED

[dev]
' >.keynook
  expect_eq "a changed project file needs allowing again" "$(prof)" "prof-base"
)

# The clipboard is the person's own outside CI, so only CI checks it.
paste=()
[ "${CI:-}" = true ] && case $system in
  macos) paste=(pbpaste) ;;
  windows) paste=("$pwsh" -NoProfile -NonInteractive -Command Get-Clipboard) ;;
  linux)
    if [ -n "${WAYLAND_DISPLAY:-}" ] && command -v wl-paste >/dev/null; then
      paste=(wl-paste -n)
    elif [ -n "${DISPLAY:-}" ] && command -v xclip >/dev/null; then
      paste=(xclip -o -selection clipboard)
    fi
    ;;
esac
if [ ${#paste[@]} -gt 0 ]; then
  # Long enough to read it back, however slowly the reader starts.
  copied_at=$SECONDS
  kn copy E2E_IMPORTED --clear-after 30 >/dev/null 2>&1 || fail "copy failed: $(kn copy E2E_IMPORTED --clear-after 30 2>&1)"
  got=$("${paste[@]}" | tr -d '\r')
  expect_eq "copy puts the value on the clipboard" "${got%$'\n'}" "imported value"
  while [ $((SECONDS - copied_at)) -lt 34 ]; do sleep 1; done
  got=$("${paste[@]}" 2>/dev/null | tr -d '\r' || true)
  expect_lacks "the clipboard clears itself" "$got" "imported value"
else
  skip "the clipboard (CI only, and it needs a display on Linux)"
fi

case $system in
  macos) store=Keychain ;;
  linux) store="Secret Service" ;;
  windows) store="Credential Manager" ;;
esac
expect_has "doctor checks the secret store" "$(kn doctor 2>&1 || true)" "$store"

if command -v tmux >/dev/null && [ "$system" != windows ]; then
  tmux_socket="keynook-e2e-$$"
  tmux -L "$tmux_socket" new-session -d -s e2e -x 110 -y 32 \
    env KEYNOOK_CONFIG_DIR="$KEYNOOK_CONFIG_DIR" KEYNOOK_SERVICE_PREFIX="$KEYNOOK_SERVICE_PREFIX" \
    KEYNOOK_NO_UPDATE_CHECK=1 TERM=xterm-256color "$program" ui
  screen() { sleep 1.5; tmux -L "$tmux_socket" capture-pane -p -t e2e; }
  screen >/dev/null
  # The first run offers setup; escape leaves things as they are.
  tmux -L "$tmux_socket" send-keys -t e2e Escape
  shown=$(screen)
  expect_has "the full-screen view lists the keys" "$shown" "E2E_RENAMED"
  expect_lacks "it opens with values hidden" "$shown" "second value"
  tmux -L "$tmux_socket" send-keys -t e2e Tab
  expect_has "tab shows the values" "$(screen)" "values shown"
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

for name in "${names[@]}"; do kn remove "$name" --yes >/dev/null 2>&1 || true; done
expect_has "remove leaves no keys" "$(kn list 2>&1)" "No keys yet"

# The real thing uses Keynook's real prefix: on a person's computer, its uninstall would
# delete their keys. So it runs only on a GitHub Actions runner, which is thrown away.
if [ "${CI:-}" = true ] && [ "${GITHUB_ACTIONS:-}" = true ] && [ "${KEYNOOK_E2E_REAL:-}" = 1 ]; then
  # The runner's own home folder: the system's tools find the login keychain and the
  # session through it, and the runner is thrown away afterwards.
  echo "e2e: the real thing, in this runner's home folder"
  home=$HOME
  mkdir -p "$work/bin"
  bin="$work/bin/$(basename "$program")"
  cp "$program" "$bin"
  unset KEYNOOK_CONFIG_DIR KEYNOOK_SERVICE_PREFIX XDG_CONFIG_HOME
  case $system in
    macos) export SHELL=/bin/zsh; startup="$home/.zshrc"; config="$home/.config/keynook" ;;
    linux) export SHELL=/bin/bash; startup="$home/.bashrc"; config="$home/.config/keynook" ;;
    windows)
      config="$(cygpath -u "$APPDATA")/keynook"
      startup=$("$pwsh" -NoProfile -NonInteractive -Command '[Console]::Out.Write($PROFILE)')
      startup=$(cygpath -u "$startup")
      ;;
  esac
  real() { within 60 "$bin" "$@"; }
  real setup >/dev/null 2>&1 || fail "setup failed: $(real setup 2>&1 || true)"
  expect_has "setup connects the shell's startup file" "$(cat "$startup")" ">>> keynook >>>"
  case $system in
    macos) [ -f "$home/Library/LaunchAgents/keynook.publish.plist" ] || fail "setup installed no LaunchAgent" ;;
    linux) [ -f "$home/.config/autostart/keynook-publish.desktop" ] || fail "setup installed no autostart entry" ;;
    windows) schtasks.exe //Query //TN 'Keynook\Publish' >/dev/null 2>&1 || fail "setup installed no logon task" ;;
  esac
  ok "setup installs the login item"
  printf 'real-value' | real add E2E_REAL >/dev/null 2>&1 || fail "add failed: $(printf x | "$bin" add E2E_REAL 2>&1 || true)"
  names+=(E2E_REAL)
  case $system in
    macos) security find-generic-password -s keynook.E2E_REAL >/dev/null 2>&1 || fail "add stored no Keychain item" ;;
    windows) grep -qi 'Target:.*keynook\.E2E_REAL' <<<"$(cmdkey.exe //list:keynook.E2E_REAL 2>&1)" || fail "add stored no credential" ;;
    linux) ;;
  esac
  ok "add stores the key under the real prefix"
  case $system in
    macos) expect_eq "a key that goes everywhere reaches the launchd session" "$(launchctl getenv E2E_REAL)" "real-value" ;;
    linux)
      if systemctl --user show-environment >/dev/null 2>&1; then
        expect_has "a key that goes everywhere reaches the systemd environment" "$(systemctl --user show-environment)" "E2E_REAL=real-value"
      else
        skip "no systemd user session, so apps get no keys here"
      fi
      ;;
    windows) skip "apps don't get keys on Windows" ;;
  esac
  case $system in
    # Interactive, reading the startup file setup changed; without the system's own
    # startup files, which on a runner may stop to ask something.
    macos) got=$(printf 'printf "[%%s]" "$E2E_REAL"\nexit\n' | within 30 zsh -d -i 2>/dev/null || true) ;;
    linux) got=$(printf 'printf "[%%s]" "$E2E_REAL"\nexit\n' | within 30 bash -i 2>/dev/null || true) ;;
    windows) got=$(within 60 "$pwsh" -NonInteractive -Command '[Console]::Out.Write("[" + $env:E2E_REAL + "]")') ;;
  esac
  expect_has "a new shell has the key" "$got" "[real-value]"
  real uninstall --yes >/dev/null 2>&1 || fail "uninstall failed"
  [ ! -e "$bin" ] || fail "uninstall left the program"
  ok "uninstall removes the program"
  [ ! -e "$config" ] || fail "uninstall left $config"
  ok "uninstall removes Keynook's folder"
  expect_lacks "uninstall removes the startup line" "$(cat "$startup" 2>/dev/null || true)" ">>> keynook >>>"
  case $system in
    macos)
      [ ! -e "$home/Library/LaunchAgents/keynook.publish.plist" ] || fail "uninstall left the LaunchAgent"
      expect_eq "uninstall takes the key out of the launchd session" "$(launchctl getenv E2E_REAL || true)" ""
      if security find-generic-password -s keynook.E2E_REAL >/dev/null 2>&1; then fail "uninstall left the Keychain item"; fi
      ;;
    linux) [ ! -e "$home/.config/autostart/keynook-publish.desktop" ] || fail "uninstall left the autostart entry" ;;
    windows)
      if schtasks.exe //Query //TN 'Keynook\Publish' >/dev/null 2>&1; then fail "uninstall left the logon task"; fi
      # cmdkey repeats the name in its "none found" answer, so only a Target line counts.
      if grep -qi 'Target:.*keynook\.E2E_REAL' <<<"$(cmdkey.exe //list:keynook.E2E_REAL 2>&1)"; then fail "uninstall left the credential"; fi
      ;;
  esac
  ok "uninstall removes the login item and the stored key"
fi

summary="e2e: $(basename "$archive"): $passed checks passed"
for reason in ${skipped[@]+"${skipped[@]}"}; do summary+="; skipped: $reason"; done
echo "$summary"
finished=yes
