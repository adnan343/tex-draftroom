# TeX Draftroom v0.3.2 installer release checkpoint

## Milestone 1 · Scope and packaging plan

**Changed** — Established the release target as `ide-v0.3.2` and recorded the packaging plan. Linux x64 gets Debian, RPM, and pacman packages. Windows x64 gets a per-user NSIS installer. macOS gets separate disk images for Intel and Apple Silicon with an Applications shortcut.

**Verified** — The checkout started clean on `main` at `04987aa`. The existing native build makes a complete Electron payload with the compact TeX Live distribution. Its verification script already checks pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX without system TeX. The new installers can reuse that payload and those checks.

**Remaining** — Implement packaging and installed-payload checks, run the four native GitHub Actions jobs, publish the six installers with checksums, and verify the public release. The new release is scoped to installers. The earlier v0.3.1 release holds the portable archives.

## Milestone 2 · Installer implementation

**Changed** — Added the DEB, RPM, pacman, NSIS, and DMG build steps and updated the release workflow to collect six installer files. Linux packages install under `/opt/tex-draftroom` with a launcher and application menu entry. The Windows installer adds a Start menu shortcut and an uninstaller. The DMGs expose the app and an Applications shortcut. Updated the download instructions and bumped the IDE version to `0.3.2`.

**Verified** — The existing Node tests and Vite production build passed. The shell scripts and packaging module passed syntax checks, the workflow YAML parsed, and `git diff --check` passed.

**Remaining** — Run the native packaging workflow on `release/ide-v0.3.2-build`. The Linux job installs each format with its distribution package manager in a clean container. Windows runs silent setup and removal. Both macOS jobs mount their images and verify the signed app. Each format must pass bundled LaTeX PDF checks before publication.
