%global __os_install_post %{nil}
%global _build_id_links none
%global debug_package %{nil}
%global _binary_payload w19.zstdio

Name: tex-draftroom
Version: @VERSION@
Release: 1%{?dist}
Summary: Native Rust desktop LaTeX IDE with an integrated PDF preview
# Bundled dependencies carry their own licenses and notices in the app and TeX Live resources.
License: MIT
URL: https://github.com/adnan343/tex-draftroom
Source0: %{url}/archive/@COMMIT@.tar.gz
ExclusiveArch: x86_64
AutoReqProv: no
BuildRequires: ca-certificates, cargo, curl, diffutils, file, gcc, glibc-devel, make, nodejs24, patch, rust, tar, xz, zlib-devel
BuildRequires: fontconfig
Requires: glibc >= 2.34, mesa-libGL, mesa-libEGL, libxkbcommon, fontconfig, ca-certificates, curl, tar

%description
A native Rust LaTeX IDE with continuous pure-Rust PDF rendering, instant in-memory SyncTeX,
native Git source control, and a compact TeX Live toolchain for offline builds.

%prep
%autosetup -n tex-draftroom-@COMMIT@

%build
cd ide
cargo build --release --locked
node desktop/package.mjs

%install
bundle="$PWD/ide/release/TeX Draftroom-linux-x64"
install -d "%{buildroot}/opt/tex-draftroom" "%{buildroot}%{_bindir}"
cp -a "$bundle/." "%{buildroot}/opt/tex-draftroom/"
chmod -R a+rX "%{buildroot}/opt/tex-draftroom"
chmod 755 "%{buildroot}/opt/tex-draftroom/tex-draftroom"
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
cargo test --locked
"$PWD/release/TeX Draftroom-linux-x64/tex-draftroom" --verify-bundled-tex "$PWD/release/TeX Draftroom-linux-x64/resources/texlive"

%files
/opt/tex-draftroom
%{_bindir}/tex-draftroom
%{_datadir}/applications/tex-draftroom.desktop
%{_datadir}/icons/hicolor/512x512/apps/tex-draftroom.png
