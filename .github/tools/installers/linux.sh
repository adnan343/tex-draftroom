#!/usr/bin/env bash
set -euo pipefail

bundle=$1
output=$2
version=$3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tree="$work/tree"
stem="$output/tex-draftroom-ide-$version"

install -d "$tree/opt/tex-draftroom" "$tree/usr/bin" "$tree/usr/share/applications"
cp -a "$bundle/." "$tree/opt/tex-draftroom/"
chmod -R a+rX "$tree"
chmod 4755 "$tree/opt/tex-draftroom/chrome-sandbox"
ln -s /opt/tex-draftroom/tex-draftroom "$tree/usr/bin/tex-draftroom"
install -Dm644 "$bundle/resources/tex-draftroom.png" "$tree/usr/share/icons/hicolor/512x512/apps/tex-draftroom.png"
cat > "$tree/usr/share/applications/tex-draftroom.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=TeX Draftroom
Comment=Edit LaTeX projects and compile PDFs
Exec=tex-draftroom
Icon=tex-draftroom
Categories=Office;Education;
Terminal=false
DESKTOP

install -d "$tree/DEBIAN"
cat > "$tree/DEBIAN/control" <<CONTROL
Package: tex-draftroom
Version: $version
Section: editors
Priority: optional
Architecture: amd64
Maintainer: TeX Draftroom <adnan343@users.noreply.github.com>
Homepage: https://github.com/adnan343/tex-draftroom
Depends: libc6 (>= 2.34), libgtk-3-0t64 | libgtk-3-0, libasound2t64 | libasound2, libnss3, libgbm1, libxss1, libxkbcommon0, libudev1, libatk-bridge2.0-0t64 | libatk-bridge2.0-0, libcups2t64 | libcups2, libxcomposite1, libxdamage1, libxrandr2, fontconfig, fonts-dejavu-core, ca-certificates, curl, tar
Description: Desktop LaTeX IDE with an integrated PDF preview
 Includes a compact TeX Live toolchain for compiling LaTeX projects offline.
CONTROL
dpkg-deb --root-owner-group -Zgzip -z6 --build "$tree" "$stem-linux-amd64.deb"
rm -r "$tree/DEBIAN"

cat > "$work/tex-draftroom.spec" <<SPEC
%global __os_install_post %{nil}
%global _build_id_links none
%global _binary_payload w7.zstdio
Name: tex-draftroom
Version: $version
Release: 1
Summary: Desktop LaTeX IDE with an integrated PDF preview
License: MIT
URL: https://github.com/adnan343/tex-draftroom
BuildArch: x86_64
AutoReqProv: no
Requires: glibc >= 2.34, gtk3, alsa-lib, nss, mesa-libgbm, libXScrnSaver, libxkbcommon, systemd-libs, at-spi2-core, cups-libs, libXcomposite, libXdamage, libXrandr, fontconfig, dejavu-sans-fonts, ca-certificates, curl, tar

%description
A LaTeX editor with an integrated PDF preview and a compact TeX Live toolchain.

%install
mkdir -p "%{buildroot}"
cp -a "\$DRAFTROOM_INSTALL_ROOT/." "%{buildroot}/"

%files
/opt/tex-draftroom
/usr/bin/tex-draftroom
/usr/share/applications/tex-draftroom.desktop
/usr/share/icons/hicolor/512x512/apps/tex-draftroom.png
SPEC
DRAFTROOM_INSTALL_ROOT="$tree" rpmbuild -bb --define "_topdir $work/rpm" "$work/tex-draftroom.spec"
mv "$work/rpm/RPMS/x86_64/tex-draftroom-$version-1.x86_64.rpm" "$stem-linux-x86_64.rpm"

install -d "$work/arch"
cat > "$work/arch/PKGBUILD" <<PKGBUILD
pkgname=tex-draftroom
pkgver=$version
pkgrel=1
pkgdesc='Desktop LaTeX IDE with an integrated PDF preview'
arch=('x86_64')
url='https://github.com/adnan343/tex-draftroom'
license=('MIT')
depends=('glibc' 'gtk3' 'alsa-lib' 'nss' 'mesa' 'libxss' 'libxkbcommon' 'systemd-libs' 'at-spi2-core' 'libcups' 'libxcomposite' 'libxdamage' 'libxrandr' 'fontconfig' 'ttf-dejavu' 'ca-certificates' 'curl' 'tar')
options=('!strip' '!debug' '!zipman' '!purge')
package() {
  cp -a /payload/. "\$pkgdir/"
  install -Dm644 /payload/opt/tex-draftroom/LICENSE "\$pkgdir/usr/share/licenses/tex-draftroom/LICENSE"
}
PKGBUILD
docker run --rm \
  --volume "$work/arch:/build" \
  --volume "$tree:/payload:ro" \
  --workdir /build archlinux:base-devel bash -eu -c '
    useradd --uid "$1" builder
    runuser -u builder -- env PKGEXT=.pkg.tar.zst makepkg --nodeps --noconfirm
  ' bash "$(id -u)"
mv "$work/arch/tex-draftroom-$version-1-x86_64.pkg.tar.zst" "$stem-linux-x86_64.pkg.tar.zst"
