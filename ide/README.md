# TeX Draftroom desktop IDE

Open a LaTeX project folder, edit its source, and compile a PDF offline with the LaTeX toolchain included in the download. The app launches with **Field Notes**, an editable example with a bibliography and an included second page.

## Download and launch

Download the archive for your operating system and CPU. The archive includes pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX. TeX Draftroom uses an existing LaTeX installation when it finds one. [IDE v0.2.0 downloads and checksums](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.2.0)

### Linux x64

```sh
sha256sum tex-draftroom-ide-0.2.0-linux-x64.tar.gz
tar -xzf tex-draftroom-ide-0.2.0-linux-x64.tar.gz
cd "TeX Draftroom-linux-x64"
./tex-draftroom
```

### Windows 11 x64

Extract the entire ZIP using **Extract All**, open **TeX Draftroom-win32-x64**, and launch `tex-draftroom.exe`. Keep the executable alongside its DLLs and `resources` folder. The build is unsigned.

```powershell
Get-FileHash .\tex-draftroom-ide-0.2.0-windows-x64.zip -Algorithm SHA256
```

### macOS 13 or later

Choose the Apple Silicon (`arm64`) archive for an Apple M-series chip, or the Intel (`x64`) archive for an Intel processor. Unzip it and open **TeX Draftroom.app**. You can move the app to **Applications**.

On Apple Silicon, the bundled Biber bibliography processor requires macOS 14.2 or later.

The bundled app uses an ad-hoc signature. If macOS asks you to approve it, first verify the archive hash, then follow Apple’s per-app instructions. [Apple’s app-opening guide](https://support.apple.com/en-us/102445)

```sh
shasum -a 256 tex-draftroom-ide-0.2.0-macos-arm64.zip
```

Use the `macos-x64.zip` filename on Intel. On each platform, compare the reported hash with the corresponding line in the release’s `SHA256SUMS` file.

The bundle is based on TinyTeX and covers the included example and common article, Beamer, and IEEE projects. Projects that require packages or external programs beyond the bundle can use a system TeX distribution. [TinyTeX package and source information](https://github.com/rstudio/tinytex-releases)

## Run from source

Install Node.js 22.13 or later, pnpm, and a TeX distribution with `latexmk` and `synctex`. The IDE can use TeX installed by the [setup packages](../README.md#quick-start), by MacTeX, or through your system's TeX Live installation. It checks its bundled installer locations and your `PATH` when looking for TeX.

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
- Use the PDF toolbar to change pages, zoom, or export the last successful PDF.
- Use **Appearance** in the top toolbar to choose **System**, **Light**, or **Dark**. The default follows your operating system, and your choice is remembered across launches.

| Action | Linux and Windows | macOS |
| --- | --- | --- |
| Open folder | Ctrl+O | Command+O |
| Save source | Ctrl+S | Command+S |
| Compile | Ctrl+Enter | Command+Enter |
| Jump to PDF | Ctrl+Alt+J | Command+Option+J |
| Find in source | Ctrl+F | Command+F |

## Package and test

```sh
pnpm test
pnpm package
```

The portable app is written to `ide/release/` for the host OS and CPU. Run `tex-draftroom` on Linux, open the app bundle on macOS, or launch `tex-draftroom.exe` on Windows. Keep the executable with the rest of the bundle. Packaging downloads the pinned TinyTeX runtime, installs additional TeX packages, and builds a portable Perl runtime on Linux and macOS. Package on the target OS and CPU. Windows packages are unsigned and macOS packages are ad-hoc signed.

The workspace integration test uses an installed TeX distribution to check building, SyncTeX, and diagnostic recovery. Release builds also test the packaged toolchain with no system TeX on the search path.
