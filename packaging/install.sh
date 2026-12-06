#!/bin/sh
# Installs Keynook @VERSION@ on macOS or Linux, without sudo:
#
#   curl -fsSL https://github.com/tyldra/keynook/releases/latest/download/install.sh | sh
#
# It downloads this release's archive, checks it against the SHA-256 below, and
# puts keynook in ~/.local/bin, or in KEYNOOK_INSTALL_DIR. In Keynook's settings
# folder it leaves a receipt, script-install, with that program's path, so the
# program knows it may update itself. It changes nothing else. keynook uninstall
# removes both.
#
# scripts/install-scripts.sh in tyldra/keynook fills in the version and the
# checksums; each release has its own copy.
set -eu

say() { printf '%s\n' "$*"; }
fail() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

# Everything runs from here, called on the last line, so a download cut short
# runs nothing.
main() {
  if [ "$(id -u)" = 0 ] && [ -n "${SUDO_USER:-}" ]; then
    fail "run it without sudo: it installs for you alone, in your home folder"
  fi
  command -v curl >/dev/null 2>&1 || fail "it needs curl"

  case "$(uname -s)" in
    Darwin)
      major=$(sw_vers -productVersion | cut -d. -f1)
      [ "$major" -ge 15 ] || fail "Keynook needs macOS 15 or later"
      platform=macos expected=@SHA256_MACOS@
      ;;
    Linux)
      case "$(uname -m)" in
        x86_64 | amd64) platform=linux-x86_64 expected=@SHA256_LINUX_X86_64@ ;;
        aarch64 | arm64) platform=linux-aarch64 expected=@SHA256_LINUX_AARCH64@ ;;
        *) fail "there is no Keynook for $(uname -m)" ;;
      esac
      ;;
    *) fail "on Windows, use install.ps1; there is no Keynook for $(uname -s)" ;;
  esac

  folder=${KEYNOOK_INSTALL_DIR:-$HOME/.local/bin}
  existing=$(command -v keynook 2>/dev/null || true)
  if [ -n "$existing" ] && [ "$existing" != "$folder/keynook" ]; then
    fail "Keynook is already installed, at $existing. Update it with: keynook update"
  fi
  [ ! -L "$folder/keynook" ] || fail "$folder/keynook is a link to another copy. Update it with: keynook update"

  work=$(mktemp -d)
  # In bash 3.2, the macOS bash, an unset variable under set -u runs the EXIT
  # trap with status 0, so the script would report success. It succeeds only
  # once its last line has set finished=yes.
  finished=no
  finish() {
    rc=$?
    rm -rf "$work"
    [ "$finished" = yes ] || [ "$rc" -ne 0 ] || rc=1
    exit "$rc"
  }
  trap finish EXIT
  trap 'exit 1' HUP INT TERM
  archive=keynook-@VERSION@-$platform.tar.gz
  say "Downloading Keynook @VERSION@..."
  curl -fsSL --retry 3 -o "$work/$archive" "@BASE@/$archive" || fail "couldn't download @BASE@/$archive"
  actual=$(sha256 "$work/$archive")
  [ "$actual" = "$expected" ] || fail "the download doesn't match its checksum, so nothing was installed"
  tar -xzf "$work/$archive" -C "$work" keynook
  mkdir -p "$folder"
  # Moved into place from the same folder, so a keynook that is running keeps
  # its own file.
  cp "$work/keynook" "$folder/.keynook-install-$$"
  chmod 755 "$folder/.keynook-install-$$"
  mv -f "$folder/.keynook-install-$$" "$folder/keynook"
  # Last, so it never names a program that isn't there.
  if [ -n "${KEYNOOK_CONFIG_DIR:-}" ]; then
    settings=$KEYNOOK_CONFIG_DIR
  else
    # As Keynook reads it: a relative XDG_CONFIG_HOME doesn't count.
    case ${XDG_CONFIG_HOME:-} in
      /*) settings=$XDG_CONFIG_HOME/keynook ;;
      *) settings=$HOME/.config/keynook ;;
    esac
  fi
  program=$(CDPATH='' cd -- "$folder" && pwd -P)/keynook
  (umask 077 && mkdir -p "$settings" && printf '%s\n' "$program" >"$settings/script-install") ||
    say "Couldn't write $settings/script-install, so Keynook won't update itself."
  say "Installed $folder/keynook."
  case ":$PATH:" in
    *":$folder:"*) say "Run keynook to finish: it offers to connect your terminals and apps." ;;
    *)
      say "Run $folder/keynook to finish: it offers to connect your terminals and apps."
      say "Terminals you connect find keynook by themselves; elsewhere, add $folder to your PATH."
      ;;
  esac
  finished=yes
}

main
