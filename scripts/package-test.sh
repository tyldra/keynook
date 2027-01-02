#!/usr/bin/env bash
# Tests a Keynook Linux package the way someone who installs it from Tyldra's
# repositories would use it, in fresh containers: Ubuntu and Debian for a .deb,
# Fedora for an .rpm, Alpine for an .apk and Arch for a .pkg.tar.zst (x86_64
# only: Arch has no Arm image), on this machine's architecture. Needs Docker and
# nfpm (from PATH, or NFPM).
#
#   ./scripts/package-test.sh <package> <newer package> <newer version>
#
# The newer package is linux-packages.sh's with another version. In each
# container it
#   - installs the package and checks the program, its shell completions and the
#     licenses of what it contains;
#   - has keynook believe a newer one is out (its curl is a stand-in) and runs
#     keynook update, which says the package manager doesn't have it yet; offers
#     it in a repository and runs keynook update again, which updates with the
#     package manager (on Arch it says to run pacman -Syu and changes nothing);
#   - runs keynook uninstall with the repository's files in place, as the
#     README's install steps add them, and no other Tyldra package: the package,
#     the repository's files, its key and its downloaded lists go;
#   - runs keynook uninstall with another Tyldra package installed: only keynook
#     goes, and the repository stays for the other package.
# The containers have no Secret Service, so uninstall reports that it couldn't
# reach the keys; there are none to delete.
set -euo pipefail

if [[ ${1:-} == --inside ]]; then
  kind=$2 package=$3 version=$4 newer=$5 newer_version=$6 other=$7
  fail() { echo "package-test: FAIL: $*" >&2; exit 1; }
  ok() { echo "package-test: ok: $*"; }
  export CI=true
  mkdir -p /repo
  case $kind in
    deb)
      export DEBIAN_FRONTEND=noninteractive
      apt-get update -qq >/dev/null
      apt-get install -y -qq apt-utils >/dev/null 2>&1
      install_keynook() { apt-get install -y -qq "$package" >/dev/null; }
      install_other() { dpkg -i "$other" >/dev/null; }
      installed() { grep -q 'ok installed' <<<"$(dpkg-query --show --showformat '${Status}' "$1" 2>/dev/null)"; }
      package_version() { dpkg-query --show --showformat '${Version}' keynook; }
      remove_keynook() { dpkg --purge keynook >/dev/null; }
      offer_newer() {
        cp "$newer" /repo
        (cd /repo && apt-ftparchive packages . >Packages)
        echo 'deb [trusted=yes] file:/repo ./' >/etc/apt/sources.list.d/test.list
      }
      stop_offering() { rm /etc/apt/sources.list.d/test.list && apt-get update -qq >/dev/null; }
      lists=/var/lib/apt/lists/tyldra.github.io_packages_apt_dists_stable_main_binary-$(dpkg --print-architecture)_Packages
      repo_files=(/etc/apt/sources.list.d/tyldra.sources /etc/apt/keyrings/tyldra.asc "$lists")
      add_repository() {
        mkdir -p /etc/apt/keyrings
        echo "a key" >/etc/apt/keyrings/tyldra.asc
        printf '%s\n' 'Types: deb' 'URIs: https://tyldra.github.io/packages/apt' 'Suites: stable' \
          'Components: main' 'Signed-By: /etc/apt/keyrings/tyldra.asc' >/etc/apt/sources.list.d/tyldra.sources
        # An empty package list, as apt-get update leaves for a repository with nothing for
        # this architecture; apt reads it, so it has to parse.
        touch "$lists"
      }
      zsh_completion=/usr/share/zsh/vendor-completions/_keynook
      ;;
    rpm)
      dnf install -y -q gnupg2 createrepo_c >/dev/null 2>&1
      install_keynook() { dnf install -y -q "$package" >/dev/null 2>&1; }
      install_other() { rpm --install "$other"; }
      installed() { rpm --query --quiet "$1"; }
      package_version() { rpm --query --queryformat '%{VERSION}-%{RELEASE}' keynook; }
      remove_keynook() { rpm --erase keynook; }
      offer_newer() {
        cp "$newer" /repo
        createrepo_c --quiet /repo
        printf '%s\n' '[test]' 'name=test' 'baseurl=file:///repo' 'gpgcheck=0' >/etc/yum.repos.d/test.repo
      }
      stop_offering() { rm /etc/yum.repos.d/test.repo; }
      repo_files=(/etc/yum.repos.d/tyldra.repo /var/cache/libdnf5/tyldra-0123456789abcdef)
      add_repository() {
        # Disabled, so DNF doesn't try to reach it; keynook uninstall needs no repository.
        # \$basearch is DNF's, not the shell's.
        # shellcheck disable=SC2016
        printf '%s\n' '[tyldra]' 'name=Tyldra' 'baseurl=https://tyldra.github.io/packages/rpm/$basearch' \
          'enabled=0' 'gpgcheck=1' >/etc/yum.repos.d/tyldra.repo
        mkdir -p /var/cache/libdnf5/tyldra-0123456789abcdef
        # A signing key whose owner is Tyldra, as DNF imports the repository's.
        if [[ ! -e /tmp/tyldra.asc ]]; then
          export GNUPGHOME=/tmp/gnupg
          install -d -m 700 "$GNUPGHOME"
          gpg --batch --quiet --passphrase '' --quick-generate-key 'Tyldra Test <tyldra@users.noreply.github.com>' ed25519 sign never
          gpg --batch --armor --export >/tmp/tyldra.asc
        fi
        rpm --import /tmp/tyldra.asc
      }
      zsh_completion=/usr/share/zsh/site-functions/_keynook
      ;;
    apk)
      apk add -q abuild
      abuild-keygen -a -n -q >/dev/null 2>&1
      cp /root/.abuild/*.rsa.pub /etc/apk/keys/
      arch=$(apk --print-arch)
      mkdir -p "/repo/$arch"
      echo /repo >>/etc/apk/repositories
      # A repository with one version in it. Installing a file would pin that file, and nobody
      # gets updates that way.
      offer() {
        rm -f "/repo/$arch"/*
        cp "$1" "/repo/$arch/keynook-$2-r1.apk"
        (
          cd "/repo/$arch"
          apk index --quiet --allow-untrusted --description test --output APKINDEX.tar.gz -- *.apk
          abuild-sign -q -k /root/.abuild/*.rsa APKINDEX.tar.gz
        )
      }
      install_keynook() { offer "$package" "$version" && apk add -q --update-cache keynook; }
      install_other() { apk add -q --allow-untrusted "$other"; }
      installed() { apk info -e -q "$1"; }
      package_version() { apk list --installed keynook 2>/dev/null | sed 's/^keynook-\([^ ]*\)-r1 .*/\1-1/'; }
      remove_keynook() { apk del -q keynook; }
      offer_newer() { offer "$newer" "$newer_version"; }
      stop_offering() { :; }
      repo_files=(/etc/apk/keys/tyldra.rsa.pub /var/cache/apk/APKINDEX.0123abcd.tar.gz)
      add_repository() {
        echo "a key" >/etc/apk/keys/tyldra.rsa.pub
        echo https://tyldra.github.io/packages/apk >>/etc/apk/repositories
        mkdir -p /var/cache/apk
        (cd /tmp && echo tyldra >DESCRIPTION && : >APKINDEX && tar -czf /var/cache/apk/APKINDEX.0123abcd.tar.gz DESCRIPTION APKINDEX)
      }
      lists_repository() { grep -q tyldra.github.io /etc/apk/repositories; }
      zsh_completion=/usr/share/zsh/site-functions/_keynook
      ;;
    pacman)
      pacman-key --init >/dev/null 2>&1
      pacman-key --populate archlinux >/dev/null 2>&1
      # The sandbox needs kernel features a container may not have.
      install_keynook() { pacman -U --noconfirm --disable-sandbox "$package" >/dev/null; }
      install_other() { pacman -U --noconfirm --disable-sandbox "$other" >/dev/null; }
      installed() { pacman -Q "$1" >/dev/null 2>&1; }
      package_version() { pacman -Q keynook | cut -d' ' -f2; }
      offer_newer() { :; }
      stop_offering() { :; }
      repo_files=(/var/lib/pacman/sync/tyldra.db /var/cache/pacman/pkg/keynook-0.0.1-1-x86_64.pkg.tar.zst)
      # The signing key's fingerprint is in the program, so this takes the real one.
      add_repository() {
        curl -fsSL --retry 3 https://tyldra.github.io/packages/tyldra.asc | pacman-key --add - >/dev/null 2>&1
        pacman-key --lsign-key F550290DB0509814E00CA76DA6A710A98814BB40 >/dev/null 2>&1
        # \$arch is pacman's, not the shell's.
        # shellcheck disable=SC2016
        lists_repository || printf '%s\n' '[tyldra]' 'SigLevel = Required DatabaseRequired TrustedOnly' \
          'Server = https://tyldra.github.io/packages/pacman/$arch' '# after it' '[custom]' 'Server = file:///custom' >>/etc/pacman.conf
        mkdir -p /var/lib/pacman/sync /var/cache/pacman/pkg
        touch "${repo_files[@]}"
      }
      lists_repository() { grep -qE 'tyldra' /etc/pacman.conf; }
      zsh_completion=/usr/share/zsh/site-functions/_keynook
      ;;
  esac
  declare -F lists_repository >/dev/null || lists_repository() { [[ -e ${repo_files[0]} ]]; }

  install_keynook
  [[ $(keynook --version) == "$version" ]] || fail "keynook --version says $(keynook --version), not $version"
  # Fedora links /usr/sbin to /usr/bin, and keynook finds itself by its real path.
  [[ $(readlink -f "$(command -v keynook)") == /usr/bin/keynook ]] || fail "keynook isn't /usr/bin/keynook"
  for file in /usr/share/bash-completion/completions/keynook /usr/share/fish/vendor_completions.d/keynook.fish "$zsh_completion"; do
    [[ -s $file ]] || fail "no $file"
  done
  notices=/usr/share/licenses/keynook/THIRD-PARTY-NOTICES
  [[ $kind != deb ]] || notices=/usr/share/doc/keynook/copyright
  grep -q 'The Rust Project Contributors' "$notices" || fail "no third-party licenses in $notices"
  ok "installs keynook $version with its completions and licenses"

  # keynook asks GitHub through curl which release is newest.
  mkdir -p /tmp/stand-in
  name="keynook-linux-$(uname -m).tar.gz"
  cat >/tmp/stand-in/curl <<CURL
#!/bin/sh
echo '{"tag_name":"v$newer_version","assets":[{"name":"$name","browser_download_url":"https://github.com/a"},{"name":"$name.sha256","browser_download_url":"https://github.com/b"}]}'
CURL
  chmod 755 /tmp/stand-in/curl
  before=$(package_version)
  if [[ $kind != pacman ]]; then
    if said=$(PATH="/tmp/stand-in:$PATH" keynook update 2>&1); then fail "with nothing newer, keynook update said: $said"; fi
    [[ $said == *"doesn't have Keynook $newer_version yet"* ]] || fail "with nothing newer, keynook update said: $said"
    [[ $(package_version) == "$before" ]] || fail "with nothing newer, keynook update left $(package_version)"
    ok "update says the package manager doesn't have it yet"
  fi
  offer_newer
  if [[ $kind == pacman ]]; then
    if said=$(PATH="/tmp/stand-in:$PATH" keynook update 2>&1); then fail "keynook update said it updated: $said"; fi
    [[ $said == *'pacman -Syu'* ]] || fail "keynook update doesn't say to run pacman -Syu: $said"
    [[ $(package_version) == "$before" ]] || fail "keynook update changed the package"
    ok "update leaves it to pacman -Syu"
  else
    PATH="/tmp/stand-in:$PATH" keynook update >/tmp/update.log 2>&1 || fail "keynook update: $(cat /tmp/update.log)"
    [[ $(package_version) == "$newer_version-1" ]] || fail "keynook update left $(package_version): $(cat /tmp/update.log)"
    ok "update takes it from $before to $(package_version)"
    # The newer one is a stand-in; the rest needs keynook.
    remove_keynook
  fi
  stop_offering
  [[ $kind == pacman ]] || install_keynook

  add_repository
  keynook uninstall --yes
  ! installed keynook || fail "uninstall left the package"
  [[ ! -e /usr/bin/keynook ]] || fail "uninstall left /usr/bin/keynook"
  for file in "${repo_files[@]}"; do [[ ! -e $file ]] || fail "uninstall left $file"; done
  ! lists_repository || fail "uninstall left the repository listed"
  case $kind in
    rpm)
      if grep -q Tyldra <<<"$(rpm --query gpg-pubkey --queryformat '%{SUMMARY}\n' 2>/dev/null)"; then fail "uninstall left the signing key in the RPM database"; fi
      ;;
    apk) grep -q alpinelinux /etc/apk/repositories || fail "uninstall removed other repositories" ;;
    pacman)
      if pacman-key --list-keys F550290DB0509814E00CA76DA6A710A98814BB40 >/dev/null 2>&1; then fail "uninstall left the signing key"; fi
      for line in '[core]' '# after it' '[custom]' 'Server = file:///custom'; do
        grep -qxF "$line" /etc/pacman.conf || fail "uninstall removed $line from pacman.conf"
      done
      ;;
  esac
  ok "uninstall removes the package and the repository"

  install_keynook
  install_other
  add_repository
  keynook uninstall --yes
  ! installed keynook || fail "uninstall left the package beside another Tyldra package"
  installed tyldra-other || fail "uninstall removed the other Tyldra package"
  for file in "${repo_files[@]}"; do
    # Keynook's own cached download isn't the repository's.
    [[ $file == */keynook-* || -e $file ]] || fail "uninstall removed $file, which another Tyldra package needs"
  done
  lists_repository || fail "uninstall removed the repository, which another Tyldra package needs"
  ok "uninstall keeps the repository for another Tyldra package"
  exit 0
fi

if [[ $# -ne 3 ]]; then
  echo "Usage: package-test.sh <package> <newer package> <newer version>" >&2
  exit 2
fi
package=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
newer=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
pattern='^keynook-linux-(x86_64|aarch64)\.(deb|rpm|apk|pkg\.tar\.zst)$'
[[ $(basename "$newer") =~ $pattern ]] || { echo "package-test.sh: not a Keynook package: $2" >&2; exit 2; }
newer_version=$3
[[ $(basename "$package") =~ $pattern ]] || { echo "package-test.sh: not a Keynook package: $1" >&2; exit 2; }
arch=${BASH_REMATCH[1]}
version=$("$(dirname "${BASH_SOURCE[0]}")/version.sh")
case ${BASH_REMATCH[2]} in
  deb) kind=deb packager=deb images=(ubuntu:24.04 debian:13) ;;
  rpm) kind=rpm packager=rpm images=(fedora:43) ;;
  apk) kind=apk packager=apk images=(alpine:3.24) ;;
  pkg.tar.zst) kind=pacman packager=archlinux images=(archlinux:latest) ;;
esac
if [[ $kind == pacman && $arch != x86_64 ]]; then
  echo "package-test: Arch has no $arch image, so $(basename "$package") isn't tested"
  exit 0
fi

# Another Tyldra package, for the uninstall beside it.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat >"$work/nfpm.yaml" <<'NFPM'
name: tyldra-other
arch: all
version: 1.0.0
release: 1
maintainer: Tyldra <tyldra@users.noreply.github.com>
vendor: Tyldra
license: Apache-2.0
description: another Tyldra package
archlinux:
  packager: Tyldra <tyldra@users.noreply.github.com>
NFPM
other="$work/other.${package##*.}"
[[ $kind != pacman ]] || other="$work/other.pkg.tar.zst"
"${NFPM:-nfpm}" package --config "$work/nfpm.yaml" --packager "$packager" --target "$other" >/dev/null
chmod 755 "$work"

script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
for image in "${images[@]}"; do
  echo "package-test: $(basename "$package") in $image"
  # Alpine comes without bash.
  docker run --rm -v "$package:/tmp/$(basename "$package"):ro" -v "$newer:/tmp/newer/$(basename "$newer"):ro" \
    -v "$other:/tmp/$(basename "$other"):ro" -v "$script:/tmp/package-test.sh:ro" "$image" \
    sh -c 'command -v bash >/dev/null || apk add -q bash; exec bash /tmp/package-test.sh "$@"' sh \
    --inside "$kind" "/tmp/$(basename "$package")" "$version" "/tmp/newer/$(basename "$newer")" "$newer_version" "/tmp/$(basename "$other")"
done
