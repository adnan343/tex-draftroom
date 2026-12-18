#!/usr/bin/env bash
set -euo pipefail

output=$1
version=$2
checks=$(mktemp -d)
trap 'rm -rf "$checks"' EXIT
mkdir -p "$output/first-launch-linux-x64"
sha256sum "release/TeX Draftroom-linux-x64/tex-draftroom" | cut -d ' ' -f 1 > "$checks/bin.sha256"
sha256sum assets/tex-draftroom.png | cut -d ' ' -f 1 > "$checks/icon.sha256"

verify='
  test "$(sha256sum /opt/tex-draftroom/tex-draftroom | cut -d " " -f 1)" = "$(cat /checks/bin.sha256)"
  tex-draftroom --version | grep -q "linux/x86_64"
  test -f /usr/share/applications/tex-draftroom.desktop
  grep -qx "Icon=tex-draftroom" /usr/share/applications/tex-draftroom.desktop
  test "$(sha256sum /usr/share/icons/hicolor/512x512/apps/tex-draftroom.png | cut -d " " -f 1)" = "$(cat /checks/icon.sha256)"
  tex-draftroom --verify-bundled-tex /opt/tex-draftroom/resources/texlive
  tex-draftroom --smoke-test "/evidence/$3"
'
stem="/installers/tex-draftroom-ide-$version"
mounts=(
  --volume "$output:/installers:ro"
  --volume "$checks:/checks:ro"
  --volume "$output/first-launch-linux-x64:/evidence"
)
docker run --rm "${mounts[@]}" -e DEBIAN_FRONTEND=noninteractive ubuntu:24.04 bash -euc '
  apt-get update
  apt-get -y --no-install-recommends install "$1"
  dpkg-query -W tex-draftroom
  eval "$2"
  dpkg -r tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-amd64.deb" "$verify" ubuntu

docker run --rm "${mounts[@]}" fedora:44 bash -euc '
  dnf -y --setopt=install_weak_deps=False install "$1"
  rpm -q tex-draftroom
  eval "$2"
  rpm -e tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-x86_64.rpm" "$verify" fedora

docker run --rm "${mounts[@]}" archlinux:base bash -euc '
  pacman -Syu --noconfirm
  pacman -U --noconfirm "$1"
  pacman -Q tex-draftroom
  eval "$2"
  pacman -R --noconfirm tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-x86_64.pkg.tar.zst" "$verify" arch
