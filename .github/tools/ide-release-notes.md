Full TeX Live downloads now start with a regional CTAN mirror. If a mirror stalls or fails, TeX Draftroom retries from another mirror and keeps the packages already installed. A growing archive counts as progress even while the package counter pauses.

The download adds about 1.5–2 GiB and requires several GiB of free space. The installed TeX packages are available offline. The desktop archives still include the compact toolchain, so the **Field Notes** example can compile immediately.

| Platform | Archive |
| --- | --- |
| Linux x64 | `tex-draftroom-ide-0.3.1-linux-x64.tar.gz` |
| Windows 11 x64 | `tex-draftroom-ide-0.3.1-windows-x64.zip` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.3.1-macos-arm64.zip` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.3.1-macos-x64.zip` |

The bundle supports common article, Beamer, and IEEE projects. The IDE can also use an existing system TeX installation.

On Apple Silicon, the bundled Biber bibliography processor requires macOS 14.2 or later.

The Windows app is unsigned. The macOS bundles are ad-hoc signed. Compare your archive with its entry in `SHA256SUMS`. [Launch instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-launch)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and Linux and macOS Perl source archives are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)

All four packages were tested using their bundled LaTeX toolchain on native runners without a system TeX installation.
