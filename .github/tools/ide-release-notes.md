TeX Draftroom **v0.5.1** makes the native Rust desktop IDE **over 50% faster** and **over 50% smaller** across binaries, unpacked bundles, and installers while keeping full offline LaTeX compilation and Git support intact.

### Highlights

- **50%+ smaller bundle & installers**: Native executable shrunk from ~17.6 MB to ~9.1 MB (-48%) via fat LTO, lean GUI/PDF feature sets, native OS font loading, and release linker section trimming; unpacked Linux bundle shrunk from ~375 MiB to ~181 MiB (-52%) with `xz -9`, `zstd -19`, and LZMA `.dmg` installer compression.
- **3× faster LaTeX builds**: Pipelined multi-pass `pdflatex` engine overlaps preamble `.fmt` precompilation with Pass 1 and BibTeX, skips 5 MB `pdftex.map` parsing on `-draftmode` passes, pre-warms standby `pdflatex` processes, and learns direct `kpathsea` paths from `.fls` with transparent fallback (~390 ms cold multi-pass builds vs ~1,250 ms; ~30 µs cached no-op builds).
- **Sub-millisecond SyncTeX, Git & UI responsiveness**: SIMD-accelerated SyncTeX/outline/diagnostic parsing (<1 µs SyncTeX forward/inverse), cached in-process `libgit2` repository handles with single-pass config parsing, zero-copy `hayro` PDF rendering with shared `RenderCache`, cached editor galleys, and virtualized Git diffs.
- **Trimmed offline TeX Live bundle**: Retains offline pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, SyncTeX, `latexmk`, `tlmgr`, Field Notes, Beamer, IEEEtran, and `pgfplots`. Choose **Download Full TeX Live** from **Build settings** to install the complete TeX Live package set from a regional CTAN mirror. [Git setup and workflow](https://github.com/adnan343/tex-draftroom/blob/ide-v0.5.1/ide/README.md#version-control-with-git)

| Platform | Installer |
| --- | --- |
| Debian and Ubuntu, x64 | `tex-draftroom-ide-0.5.1-linux-amd64.deb` |
| Fedora, x64 | `tex-draftroom-ide-0.5.1-linux-x86_64.rpm` |
| Arch Linux, x64 | `tex-draftroom-ide-0.5.1-linux-x86_64.pkg.tar.zst` |
| Windows 11, x64 | `tex-draftroom-ide-0.5.1-windows-x64-setup.exe` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.5.1-macos-arm64.dmg` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.5.1-macos-x64.dmg` |

Windows Setup installs for the current account and is unsigned. On macOS, open the disk image and drag the ad-hoc-signed app to Applications. The bundled Biber processor on Apple Silicon requires macOS 14.2 or later.

Compare your download with its entry in `SHA256SUMS`. [Installation instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-install)

The bundled distribution is based on TeX Live and TinyTeX. Its package notices, source information, and license files are included with the toolchain. [TinyTeX for Linux and Windows](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.12.04) · [TinyTeX for macOS](https://github.com/rstudio/tinytex-releases/releases/tag/v2026.08) · [TeX Live sources](https://github.com/TeX-Live/texlive-source)
