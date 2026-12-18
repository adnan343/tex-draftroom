TeX Draftroom **v0.5.0** is a full native Rust rewrite of the desktop IDE — eliminating Electron, Chromium, Node.js, and PDF.js for dramatically faster responsiveness and over 50% smaller installers and disk footprint.

### Highlights

- **Native Rust GUI & pure-Rust PDF rendering**: Single ~17 MB executable (94% lighter than the 281 MB Electron shell) with GPU-accelerated editing and multithreaded `hayro` PDF rendering.
- **Microsecond in-memory SyncTeX**: Forward and inverse search run directly from an in-memory `.synctex.gz` spatial index (~5 µs vs ~2 ms external CLI).
- **Native LaTeX build engine**: Direct `pdflatex` / `xelatex` / `lualatex` + `bibtex` / `biber` orchestration with BLAKE3 up-to-date caching (~0.2 ms vs ~60 ms `latexmk`) and automatic `pdflatex` preamble `.fmt` precompilation for faster incremental builds.
- **In-process Git Source Control**: Status, diffs, staging, commits, and branch switching run natively via `libgit2`, while remote fetch, pull, and push use your system Git credentials and SSH setup. [Git setup and workflow](https://github.com/adnan343/tex-draftroom/blob/ide-v0.5.0/ide/README.md#version-control-with-git)
- **Trimmed offline TeX Live bundle**: Full installers and unpacked bundles are over 50% lighter while retaining offline pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX. Choose **Download Full TeX Live** from **Build settings** to add the complete package set from a regional CTAN mirror.

| Platform | Installer |
| --- | --- |
| Debian and Ubuntu, x64 | `tex-draftroom-ide-0.5.0-linux-amd64.deb` |
| Fedora, x64 | `tex-draftroom-ide-0.5.0-linux-x86_64.rpm` |
| Arch Linux, x64 | `tex-draftroom-ide-0.5.0-linux-x86_64.pkg.tar.zst` |
| Windows 11, x64 | `tex-draftroom-ide-0.5.0-windows-x64-setup.exe` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.5.0-macos-arm64.dmg` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.5.0-macos-x64.dmg` |

Windows Setup installs for the current account and is unsigned. On macOS, open the disk image and drag the ad-hoc-signed app to Applications. The bundled Biber processor on Apple Silicon requires macOS 14.2 or later.

Compare your download with its entry in `SHA256SUMS`. [Installation instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-install)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and Linux and macOS Perl source archives are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)
