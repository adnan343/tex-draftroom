Use **Source Control** in the top toolbar to manage revisions with Git. Initialize a repository or open an existing one, review staged and working tree diffs, stage changes, and write commits. Browse recent commits and their diffs, create and switch branches, and fetch, pull, or push from the same panel.

Source Control uses the Git installation on your computer and its configured credential helper or SSH setup. Set your commit name and email for each repository in **Commit identity**. [Git setup and workflow](https://github.com/adnan343/tex-draftroom/blob/ide-v0.4.0/ide/README.md#version-control-with-git)

The compact TeX Live bundle can compile PDFs immediately. Choose **Download Full TeX Live** from **Build settings** to add the complete package set from a regional CTAN mirror.

| Platform | Installer |
| --- | --- |
| Debian and Ubuntu, x64 | `tex-draftroom-ide-0.4.0-linux-amd64.deb` |
| Fedora, x64 | `tex-draftroom-ide-0.4.0-linux-x86_64.rpm` |
| Arch Linux, x64 | `tex-draftroom-ide-0.4.0-linux-x86_64.pkg.tar.zst` |
| Windows 11, x64 | `tex-draftroom-ide-0.4.0-windows-x64-setup.exe` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.4.0-macos-arm64.dmg` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.4.0-macos-x64.dmg` |

Windows Setup installs for the current account and is unsigned. On macOS, open the disk image and drag the ad-hoc-signed app to Applications. The bundled Biber processor on Apple Silicon requires macOS 14.2 or later.

Compare your download with its entry in `SHA256SUMS`. [Installation instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-install)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and Linux and macOS Perl source archives are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)
