TeX Draftroom has its own app icon on Linux, Windows, and macOS. The editor toolbar doubles as the title bar and follows the app’s System, Light, and Dark appearance settings. Window controls are provided by Electron on Linux and Windows and by macOS on Macs.

TeX Draftroom now ships as single-file installers. The compact TeX Live bundle can compile PDFs immediately. Choose **Download Full TeX Live** from **Build settings** to add the complete package set from a regional CTAN mirror.

| Platform | Installer |
| --- | --- |
| Debian and Ubuntu, x64 | `tex-draftroom-ide-0.3.4-linux-amd64.deb` |
| Fedora, x64 | `tex-draftroom-ide-0.3.4-linux-x86_64.rpm` |
| Arch Linux, x64 | `tex-draftroom-ide-0.3.4-linux-x86_64.pkg.tar.zst` |
| Windows 11, x64 | `tex-draftroom-ide-0.3.4-windows-x64-setup.exe` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.3.4-macos-arm64.dmg` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.3.4-macos-x64.dmg` |

Windows Setup installs for the current account and is unsigned. On macOS, open the disk image and drag the ad-hoc-signed app to Applications. The bundled Biber processor on Apple Silicon requires macOS 14.2 or later.

Compare your download with its entry in `SHA256SUMS`. [Installation instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-install)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and Linux and macOS Perl source archives are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)
