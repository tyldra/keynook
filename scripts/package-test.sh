#!/usr/bin/env bash
# Tests a Keynook .deb or .rpm the way someone who installs it from Tyldra's
# APT or DNF repository would use it, in fresh containers: Ubuntu and Debian
# for a .deb, Fedora for an .rpm, on this machine's architecture. Needs Docker.
#
#   ./scripts/package-test.sh <keynook-<version>-linux-<arch>.deb|.rpm>
#
# In each container it installs the package, checks the program and its shell
# completions, then runs keynook uninstall twice:
#   - with the repository's files in place, as the README's install steps add
#     them, and no other Tyldra package: the package, the repository's source
#     file, its signing key and its downloaded lists go;
#   - with another Tyldra package installed: only keynook goes, and the
#     repository stays for the other package.
# The containers have no Secret Service, so uninstall reports that it couldn't
# reach the keys; there are none to delete.
set -euo pipefail

if [[ ${1:-} == --inside ]]; then
  kind=$2 package=$3 version=$4
  fail() { echo "package-test: FAIL: $*" >&2; exit 1; }
  ok() { echo "package-test: ok: $*"; }
  export CI=true
  case $kind in
    deb)
      export DEBIAN_FRONTEND=noninteractive
      apt-get update -qq >/dev/null
      install_keynook() { apt-get install -y -qq "$package" >/dev/null; }
      installed() { dpkg-query --show --showformat '${Status}' "$1" 2>/dev/null | grep -q 'ok installed'; }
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
      add_other_package() {
        local dir=/tmp/other
        mkdir -p "$dir/DEBIAN"
        printf '%s\n' 'Package: tyldra-other' 'Version: 1.0' 'Architecture: all' \
          'Maintainer: Tyldra <tyldra@users.noreply.github.com>' 'Description: another Tyldra package' >"$dir/DEBIAN/control"
        dpkg-deb --build "$dir" /tmp/tyldra-other.deb >/dev/null
        dpkg -i /tmp/tyldra-other.deb >/dev/null
      }
      ;;
    rpm)
      dnf install -y -q gnupg2 rpm-build >/dev/null 2>&1
      install_keynook() { dnf install -y -q "$package" >/dev/null 2>&1; }
      installed() { rpm --query --quiet "$1"; }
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
      add_other_package() {
        mkdir -p /tmp/rpmbuild/SPECS
        printf '%s\n' 'Name: tyldra-other' 'Version: 1.0' 'Release: 1' 'Summary: another Tyldra package' \
          'License: Apache-2.0' 'Vendor: Tyldra' 'BuildArch: noarch' '%description' 'Another Tyldra package.' \
          '%files' >/tmp/rpmbuild/SPECS/other.spec
        rpmbuild --quiet --define '_topdir /tmp/rpmbuild' -bb /tmp/rpmbuild/SPECS/other.spec
        rpm --install /tmp/rpmbuild/RPMS/noarch/tyldra-other-1.0-1.noarch.rpm
      }
      ;;
  esac

  install_keynook
  [[ $(keynook --version) == "$version" ]] || fail "keynook --version says $(keynook --version), not $version"
  # Fedora links /usr/sbin to /usr/bin, and keynook finds itself by its real path.
  [[ $(readlink -f "$(command -v keynook)") == /usr/bin/keynook ]] || fail "keynook isn't /usr/bin/keynook"
  [[ -s /usr/share/bash-completion/completions/keynook ]] || fail "no bash completion"
  [[ -s /usr/share/fish/vendor_completions.d/keynook.fish ]] || fail "no fish completion"
  ok "installs keynook $version with its completions"

  add_repository
  keynook uninstall --yes
  ! installed keynook || fail "uninstall left the package"
  [[ ! -e /usr/bin/keynook ]] || fail "uninstall left /usr/bin/keynook"
  for file in "${repo_files[@]}"; do [[ ! -e $file ]] || fail "uninstall left $file"; done
  if [[ $kind == rpm ]] && rpm --query gpg-pubkey --queryformat '%{SUMMARY}\n' 2>/dev/null | grep -q Tyldra; then
    fail "uninstall left the signing key in the RPM database"
  fi
  ok "uninstall removes the package and the repository"

  install_keynook
  add_other_package
  add_repository
  keynook uninstall --yes
  ! installed keynook || fail "uninstall left the package beside another Tyldra package"
  installed tyldra-other || fail "uninstall removed the other Tyldra package"
  for file in "${repo_files[@]}"; do [[ -e $file ]] || fail "uninstall removed $file, which another Tyldra package needs"; done
  ok "uninstall keeps the repository for another Tyldra package"
  exit 0
fi

if [[ $# -ne 1 ]]; then
  echo "Usage: package-test.sh <keynook-<version>-linux-<arch>.deb|.rpm>" >&2
  exit 2
fi
package=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
name=$(basename "$package")
if [[ ! $name =~ ^keynook-([0-9]+\.[0-9]+\.[0-9]+)-linux-(x86_64|aarch64)\.(deb|rpm)$ ]]; then
  echo "package-test.sh: not a Keynook package: $1" >&2
  exit 2
fi
version=${BASH_REMATCH[1]}
kind=${BASH_REMATCH[3]}
case $kind in
  deb) images=(ubuntu:24.04 debian:12) ;;
  rpm) images=(fedora:43) ;;
esac
script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
for image in "${images[@]}"; do
  echo "package-test: $name in $image"
  docker run --rm -v "$package:/tmp/$name:ro" -v "$script:/tmp/package-test.sh:ro" "$image" \
    bash /tmp/package-test.sh --inside "$kind" "/tmp/$name" "$version"
done
