%global __os_install_post %{nil}
%global _build_id_links none
%global debug_package %{nil}
%global _binary_payload w7.zstdio

Name: tex-draftroom
Version: @VERSION@
Release: 1%{?dist}
Summary: Desktop LaTeX IDE with an integrated PDF preview
# Bundled dependencies carry their own licenses and notices in the app and TeX Live resources.
License: MIT
URL: https://github.com/adnan343/tex-draftroom
Source0: %{url}/archive/@COMMIT@.tar.gz
ExclusiveArch: x86_64
AutoReqProv: no
BuildRequires: ca-certificates, curl, diffutils, file, gcc, glibc-devel, make, patch, tar, xz
BuildRequires: nodejs24, nodejs24-bin, nodejs24-npm, nodejs24-npm-bin
BuildRequires: fontconfig, dejavu-sans-fonts
Requires: glibc >= 2.34, gtk3, alsa-lib, nss, mesa-libgbm, libXScrnSaver
Requires: libxkbcommon, systemd-libs, at-spi2-core, cups-libs, libXcomposite
Requires: libXdamage, libXrandr, fontconfig, dejavu-sans-fonts, ca-certificates, curl, tar

%description
A LaTeX editor with continuous PDF scrolling, SyncTeX, and a compact
TeX Live toolchain for compiling LaTeX projects offline.

%prep
%autosetup -n tex-draftroom-@COMMIT@

%build
npm install --prefix "$PWD/.build-tools" --no-audit --no-fund pnpm@11.25.0
export PATH="$PWD/.build-tools/node_modules/.bin:$PATH"
cd ide
pnpm install --frozen-lockfile
pnpm run package

%install
bundle="$PWD/ide/release/TeX Draftroom-linux-x64"
install -d "%{buildroot}/opt/tex-draftroom" "%{buildroot}%{_bindir}"
cp -a "$bundle/." "%{buildroot}/opt/tex-draftroom/"
chmod -R a+rX "%{buildroot}/opt/tex-draftroom"
chmod 4755 "%{buildroot}/opt/tex-draftroom/chrome-sandbox"
ln -s /opt/tex-draftroom/tex-draftroom "%{buildroot}%{_bindir}/tex-draftroom"
install -Dm644 "$bundle/resources/tex-draftroom.png"   "%{buildroot}%{_datadir}/icons/hicolor/512x512/apps/tex-draftroom.png"
install -d "%{buildroot}%{_datadir}/applications"
cat > "%{buildroot}%{_datadir}/applications/tex-draftroom.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=TeX Draftroom
Comment=Edit LaTeX projects and compile PDFs
Exec=tex-draftroom
Icon=tex-draftroom
Categories=Office;Education;
Terminal=false
DESKTOP

%check
cd ide
node --test test/*.test.mjs
node test/verify-bundled-tex.mjs "$PWD/release/TeX Draftroom-linux-x64/resources/texlive"

%files
/opt/tex-draftroom
%{_bindir}/tex-draftroom
%{_datadir}/applications/tex-draftroom.desktop
%{_datadir}/icons/hicolor/512x512/apps/tex-draftroom.png
