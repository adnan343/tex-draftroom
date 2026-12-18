# TeX Draftroom

TeX Draftroom is a fast, native Rust desktop LaTeX IDE with a project browser, a syntax-highlighted source editor, and a pure-Rust PDF preview. It bundles a trimmed TeX Live toolchain for offline builds, uses an in-memory SyncTeX engine for microsecond source-to-PDF navigation, precompiles document preambles for fast incremental builds, and integrates in-process Git (`libgit2`) for project revisions — with no Electron, Chromium, or Node.js runtime.

## Download the desktop IDE

**IDE v0.4.0** is available as a desktop installer.

| Platform | Download |
| --- | --- |
| Debian and Ubuntu, x64 | [DEB](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-linux-amd64.deb) |
| Fedora, x64 | [RPM](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-linux-x86_64.rpm) |
| Arch Linux, x64 | [pacman package](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-linux-x86_64.pkg.tar.zst) |
| Windows 11, x64 | [Setup EXE](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-windows-x64-setup.exe) |
| macOS 13 or later, Apple Silicon | [Apple Silicon DMG](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-macos-arm64.dmg) |
| macOS 13 or later, Intel | [Intel DMG](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.4.0/tex-draftroom-ide-0.4.0-macos-x64.dmg) |

Install and launch TeX Draftroom. The editable **Field Notes** example opens and compiles on first launch, including on a computer with no separate TeX installation. [Installation instructions](ide/README.md#download-and-install) · [Release notes and checksums](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.4.0)

On first launch, the IDE offers to download Full TeX Live if it cannot find a full installation. You can also start the download later from **Build settings**. The bundled LaTeX remains available for builds during the download.

The IDE opens regular LaTeX project folders, including extracted Overleaf exports. It supports build-on-save, selectable compilers, clickable build errors, PDF export, and two-way SyncTeX.

Open **Source Control** to review diffs, stage and commit changes, switch branches, and sync with a remote. Local Git operations run natively in-process via `libgit2`; remote fetch, pull, and push use your system Git credentials and SSH setup. [Git setup and workflow](ide/README.md#version-control-with-git)

Use **Appearance** in the title bar to choose **System**, **Light**, or **Dark**. The whole window follows your operating system by default and remembers any override across restarts. [IDE guide and source build instructions](ide/README.md)

## Open and build a project

Open a folder containing your LaTeX sources. For an Overleaf ZIP, extract the full project first so the figures, bibliography, and custom classes stay together. Use **Build settings** to select the main document and compiler. Click **Compile** to build, or enable build-on-save.

The PDF pane shows the last successful build. Use **Build log** for compiler output and **Jump to PDF** to find the current source in the preview. Clicking a location in the preview jumps to its source through SyncTeX. [Keyboard shortcuts and project guide](ide/README.md#work-in-a-project)

## Develop and contribute

See the [source and packaging instructions](ide/README.md#run-from-source) and [contribution guide](CONTRIBUTING.md). The IDE and examples are available under the [MIT License](LICENSE). Bundled dependencies retain their upstream licenses.
