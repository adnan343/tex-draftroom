# TeX Draftroom desktop IDE

Open a LaTeX project folder, edit its source, and compile a PDF offline with the LaTeX toolchain included in the download. The app launches with **Field Notes**, an editable example with a bibliography and an included second page.

## Download and install

Choose the package for your operating system and CPU. Each installer includes pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX. Compare the SHA-256 digest of your download with its entry in `SHA256SUMS`. [IDE v0.3.5 downloads and checksums](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.5)

### Linux x64

On Fedora 44 and 45, enable the Copr repository once to install TeX Draftroom and receive future releases through DNF. [TeX Draftroom on Fedora Copr](https://copr.fedorainfracloud.org/coprs/adnan343/tex-draftroom/)

```sh
sudo dnf copr enable adnan343/tex-draftroom
sudo dnf install tex-draftroom
```

To update an existing installation after enabling Copr, run `sudo dnf upgrade tex-draftroom`.

Run the command for your distribution from the directory containing the downloaded file.

| Distribution | Command |
| --- | --- |
| Debian and Ubuntu | `sudo apt install ./tex-draftroom-ide-0.3.5-linux-amd64.deb` |
| Fedora | `sudo dnf install ./tex-draftroom-ide-0.3.5-linux-x86_64.rpm` |
| Arch Linux | `sudo pacman -U ./tex-draftroom-ide-0.3.5-linux-x86_64.pkg.tar.zst` |

Launch **TeX Draftroom** from your application menu or run `tex-draftroom`.

If the app runs without a window on a Wayland desktop, try this XWayland software-rendering launch:

```sh
tex-draftroom --ozone-platform=x11 --disable-gpu
```

### Windows 11 x64

Run `tex-draftroom-ide-0.3.5-windows-x64-setup.exe` and follow the installer. Setup installs for your Windows account and adds a Start menu shortcut. The installer is unsigned.

### macOS 13 or later

Choose the Apple Silicon (`arm64`) disk image for an Apple M-series chip or the Intel (`x64`) disk image for an Intel processor. Open the `.dmg`, drag **TeX Draftroom** to **Applications**, then eject the disk image.

On Apple Silicon, the bundled Biber bibliography processor requires macOS 14.2 or later. The app uses an ad-hoc signature. If macOS asks you to approve it, verify the checksum and follow Apple’s per-app instructions. [Apple’s app-opening guide](https://support.apple.com/en-us/102445)

Portable archives are available in the [v0.3.1 release](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.1).

The bundle is based on TinyTeX and covers the included example and common article, Beamer, and IEEE projects. Projects with extra TeX packages can use Full TeX Live. Some projects also call external programs that TeX Live distributes separately. [TinyTeX package and source information](https://github.com/rstudio/tinytex-releases)

## Download Full TeX Live

If the IDE cannot find a full installation, it offers the download on first launch. Choose **Later** to keep using the compact bundle. Open **Build settings** and choose **Download Full TeX Live** whenever you need the full package set.

The download typically adds about 1.5–2 GiB and uses several GiB of disk space. The IDE keeps the installation in its own data folder and automatically uses it for new builds when ready. Editing and compilation remain available while the download runs. The IDE starts with a mirror selected by CTAN for your region. If the transfer stalls or the mirror fails, the IDE tries another mirror and resumes from the packages already installed. If you cancel, quit, or exhaust the available mirrors, use **Build settings** to resume. The download requires internet access. The installed TeX packages work offline.

## Run from source

Install Node.js 22.13 or later, pnpm, and a TeX distribution with `latexmk` and `synctex`. Source runs use an existing LaTeX installation, such as TeX Live or MacTeX. Make sure `latexmk` and `synctex` are available on your `PATH`.

From the repository root, run these commands:

```sh
cd ide
pnpm install --frozen-lockfile
pnpm start
```

The first launch may download Electron. Once installed, editing, PDF rendering, and normal LaTeX builds are local. TeX package and resource availability depends on the installed distribution and project.

## Work in a project

- Choose **Open folder** to open an existing project. For an Overleaf export, extract the ZIP and open that folder. Trust projects you recognize, since latexmk configuration can run code during a build.
- Choose **New project** to create a folder containing `main.tex`. Use the new-file action in **Files** to add a source or bibliography file.
- Use **Build settings** to select the root `.tex` file, switch between pdfLaTeX, XeLaTeX, LuaLaTeX, and the project's latexmk defaults, or change build-on-save.
- Press **Compile** when you want to build explicitly. **Build log** shows compiler output. Selecting a source diagnostic opens the file at its reported line.
- Click a spot in the built PDF to jump to the corresponding source. **Jump to PDF** uses the current source cursor. Each jump uses the last successful build.
- Scroll through the PDF. The page counter follows your position and the toolbar can jump between pages, zoom, or export the last successful PDF.
- Use **Appearance** in the top toolbar to choose **System**, **Light**, or **Dark**. The default follows your operating system, and your choice is remembered across launches.

| Action | Linux and Windows | macOS |
| --- | --- | --- |
| Open folder | Ctrl+O | Command+O |
| Save source | Ctrl+S | Command+S |
| Compile | Ctrl+Enter | Command+Enter |
| Jump to PDF | Ctrl+Alt+J | Command+Option+J |
| Find in source | Ctrl+F | Command+F |

The [two-page example](examples/two-page) is a small project for testing the editor, build-on-save, and SyncTeX. Open its folder and compile `main.tex`.

## Package and test

```sh
pnpm test
pnpm package
```

The portable app is written to `ide/release/` for the host OS and CPU. Run `tex-draftroom` on Linux, open the app bundle on macOS, or launch `tex-draftroom.exe` on Windows. Keep the executable with the rest of the bundle. Packaging downloads the pinned TinyTeX runtime, installs additional TeX packages, and builds a portable Perl runtime on Linux and macOS. Package on the target OS and CPU. Windows packages are unsigned and macOS packages are ad-hoc signed.

The workspace integration test uses an installed TeX distribution to check building, SyncTeX, and diagnostic recovery. Release builds also test the packaged toolchain with no system TeX on the search path.
