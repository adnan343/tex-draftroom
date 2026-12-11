TeX Draftroom can now download the full TeX Live package set from inside the IDE. Choose **Download Full TeX Live** on first launch, or open **Build settings** later. The download runs in the background and keeps the compact toolchain available while it finishes. Future builds use the private full installation automatically.

The download adds about 1.5–2 GiB and requires several GiB of free space. The installed TeX packages are available offline. The desktop archives still include the compact toolchain, so the **Field Notes** example can compile immediately.

| Platform | Archive |
| --- | --- |
| Linux x64 | `tex-draftroom-ide-0.3.0-linux-x64.tar.gz` |
| Windows 11 x64 | `tex-draftroom-ide-0.3.0-windows-x64.zip` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.3.0-macos-arm64.zip` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.3.0-macos-x64.zip` |

The bundle supports common article, Beamer, and IEEE projects. The IDE can also use an existing system TeX installation.

On Apple Silicon, the bundled Biber bibliography processor requires macOS 14.2 or later.

The Windows app is unsigned. The macOS bundles are ad-hoc signed. Compare your archive with its entry in `SHA256SUMS`. [Launch instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-launch)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and Linux and macOS Perl source archives are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)

All four packages were tested using their bundled LaTeX toolchain on native runners without a system TeX installation.
