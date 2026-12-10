# TeX Draftroom desktop IDE

Open a LaTeX project folder, edit its source, and compile a PDF with the TeX installation on your computer. The app launches with **Field Notes**, an editable example with a bibliography and an included second page.

## Download for Linux x64

Download the portable archive and compare its hash with `SHA256SUMS` from the release. Install TeX Live with `latexmk` and `synctex` if needed. [Linux x64 archive](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.1.1/tex-draftroom-ide-0.1.1-linux-x64.tar.gz) · [Release and checksum](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.1.1)

```sh
sha256sum tex-draftroom-ide-0.1.1-linux-x64.tar.gz
tar -xzf tex-draftroom-ide-0.1.1-linux-x64.tar.gz
cd "TeX Draftroom-linux-x64"
./tex-draftroom
```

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

The portable app is written to `ide/release/` for the host OS and CPU. Run `tex-draftroom` on Linux, open the app bundle on macOS, or launch `tex-draftroom.exe` on Windows. Keep the executable with the rest of the bundle. TeX Live remains a separate dependency. Packages produced by this command are unsigned.

The integration test uses a real TeX installation to compile a project with spaces in its path, follow SyncTeX in both directions, and verify that build errors leave the last successful PDF available.
