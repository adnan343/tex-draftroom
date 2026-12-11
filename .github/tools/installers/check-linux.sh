#!/usr/bin/env bash
set -euo pipefail

output=$1
version=$2
checks=$(mktemp -d)
trap 'rm -rf "$checks"' EXIT
mkdir -p "$checks/desktop" "$checks/test"
cp desktop/workspace.mjs "$checks/desktop/"
cp test/verify-bundled-tex.mjs "$checks/test/"
cp "$(dirname "$0")/../verify-first-launch.mjs" "$checks/test/"
mkdir -p "$output/first-launch-linux-x64"
cp -a starter "$checks/"
sha256sum "release/TeX Draftroom-linux-x64/resources/app.asar" | cut -d ' ' -f 1 > "$checks/app.sha256"
sha256sum assets/tex-draftroom.png | cut -d ' ' -f 1 > "$checks/icon.sha256"

verify='
  test "$(stat -c "%U:%G:%a" /opt/tex-draftroom/chrome-sandbox)" = root:root:4755
  test "$(sha256sum /opt/tex-draftroom/resources/app.asar | cut -d " " -f 1)" = "$(cat /checks/app.sha256)"
  test "$(ELECTRON_RUN_AS_NODE=1 tex-draftroom -p "process.platform + \"/\" + process.arch")" = linux/x64
  test -f /usr/share/applications/tex-draftroom.desktop
  grep -qx "Icon=tex-draftroom" /usr/share/applications/tex-draftroom.desktop
  test "$(sha256sum /usr/share/icons/hicolor/512x512/apps/tex-draftroom.png | cut -d " " -f 1)" = "$(cat /checks/icon.sha256)"
  node /checks/test/verify-bundled-tex.mjs /opt/tex-draftroom/resources/texlive
  DRAFTROOM_TEST_CONTAINER=1 node /checks/test/verify-first-launch.mjs /usr/bin/tex-draftroom "/evidence/$3" --check-title-bar --check-pdf-scroll
'
stem="/installers/tex-draftroom-ide-$version"
mounts=(
  --volume "$output:/installers:ro"
  --volume "$checks:/checks:ro"
  --volume "$output/first-launch-linux-x64:/evidence"
  --volume "$(readlink -f "$(command -v node)"):/usr/local/bin/node:ro"
)
docker run --rm --shm-size=512m "${mounts[@]}" -e DEBIAN_FRONTEND=noninteractive ubuntu:24.04 bash -euc '
  apt-get update
  apt-get -y --no-install-recommends install "$1" xvfb
  dpkg-query -W tex-draftroom
  eval "$2"
  dpkg -r tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-amd64.deb" "$verify" ubuntu

docker run --rm --shm-size=512m "${mounts[@]}" fedora:44 bash -euc '
  dnf -y --setopt=install_weak_deps=False install "$1" xorg-x11-server-Xvfb
  rpm -q tex-draftroom
  eval "$2"
  rpm -e tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-x86_64.rpm" "$verify" fedora

docker run --rm --shm-size=512m "${mounts[@]}" archlinux:base bash -euc '
  pacman -Syu --noconfirm xorg-server-xvfb
  pacman -U --noconfirm "$1"
  pacman -Q tex-draftroom
  eval "$2"
  pacman -R --noconfirm tex-draftroom
  test ! -e /usr/bin/tex-draftroom
' bash "$stem-linux-x86_64.pkg.tar.zst" "$verify" arch
