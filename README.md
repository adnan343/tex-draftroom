# TeX Draftroom

TeX Draftroom is a standalone desktop LaTeX IDE with a project browser, a source editor, and a PDF preview. It bundles LaTeX for offline builds and uses SyncTeX to jump between source and PDF.

## Desktop IDE

**IDE v0.3.2** is available as a desktop installer.

| Platform | Download |
| --- | --- |
| Debian and Ubuntu, x64 | [DEB](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-linux-amd64.deb) |
| Fedora, x64 | [RPM](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-linux-x86_64.rpm) |
| Arch Linux, x64 | [pacman package](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-linux-x86_64.pkg.tar.zst) |
| Windows 11, x64 | [Setup EXE](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-windows-x64-setup.exe) |
| macOS 13 or later, Apple Silicon | [Apple Silicon DMG](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-macos-arm64.dmg) |
| macOS 13 or later, Intel | [Intel DMG](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/tex-draftroom-ide-0.3.2-macos-x64.dmg) |

Install and launch TeX Draftroom. The editable **Field Notes** example opens and compiles on first launch, including on a computer with no separate TeX installation. [Installation instructions](ide/README.md#download-and-install) · [Release notes and checksums](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.2)

On first launch, the IDE offers to download Full TeX Live if it cannot find a full installation. You can also start the download later from **Build settings**. The bundled LaTeX remains available for builds during the download.

The IDE opens regular LaTeX project folders, including extracted Overleaf exports. It supports build-on-save, selectable compilers, clickable build errors, PDF export, and two-way SyncTeX.

Use **Appearance** in the top toolbar to choose **System**, **Light**, or **Dark**. It follows your operating system by default and remembers any override across restarts. [IDE guide and source build instructions](ide/README.md)

## VS Code and Zed installers

The setup packages configure **VS Code** or **Zed** with **full TeX Live 2026** on Linux, Windows, and macOS. VS Code uses LaTeX Workshop and its built-in PDF tab. Zed uses Okular on Linux, SumatraPDF on Windows, and Skim on macOS.

## Quick start

Quit the editor you want to configure and its PDF viewer if one is open. When you run the installer in a terminal, it shows this menu before downloading anything.

```text
Choose an editor
  1) VS Code
  2) Zed
Enter 1 or 2:
```

Type **1** or **2** and press Enter. Pass the editor explicitly to skip the menu.

| Platform | Choose VS Code | Choose Zed |
| --- | --- | --- |
| Linux | `./install.sh --editor vscode` | `./install.sh --editor zed` |
| Windows | `.\install-windows.cmd -Editor vscode` | `.\install-windows.cmd -Editor zed` |
| macOS | `./install-macos.sh --editor vscode` | `./install-macos.sh --editor zed` |

Unattended installs default to Zed. To configure both editors, rerun setup with the other choice. Each editor gets its own settings and both can use the same TeX installation.

### Linux

Download `tex-draftroom-linux.tar.gz` from the [latest release](https://github.com/adnan343/tex-draftroom/releases/latest). In the download directory, extract and run the installer as your regular desktop user.

```bash
tar -xzf tex-draftroom-linux.tar.gz
cd tex-draftroom
./install.sh
```

For an integrity check, run `sha256sum tex-draftroom-linux.tar.gz` and compare the result with the matching entry in `SHA256SUMS` from the release.

### Windows

Download `tex-draftroom-windows.zip` from the [latest release](https://github.com/adnan343/tex-draftroom/releases/latest). From the download directory, run the following in PowerShell as your regular desktop user.

```powershell
Expand-Archive -LiteralPath .\tex-draftroom-windows.zip -DestinationPath .
Set-Location .\tex-draftroom
.\install-windows.cmd
```

For an integrity check, run `Get-FileHash .\tex-draftroom-windows.zip -Algorithm SHA256` before extracting and compare it with the matching entry in `SHA256SUMS` from the release. Use a new terminal after setup to pick up the updated user Path.

### macOS

Download `tex-draftroom-macos.tar.gz` from the [latest release](https://github.com/adnan343/tex-draftroom/releases/latest). From your download directory, run these commands in Terminal using your normal macOS account.

```bash
shasum -a 256 tex-draftroom-macos.tar.gz
tar -xzf tex-draftroom-macos.tar.gz
cd tex-draftroom
./install-macos.sh
```

Compare the hash with the matching entry in `SHA256SUMS` before extracting. The installer selects native tools for Apple Silicon or Intel. It uses signed system installers for MacTeX and Python if needed, which can prompt for an admin password. It puts missing desktop apps in `~/Applications`.

### Install from source

Clone the repository and run `./install.sh` on Linux, `.\install-windows.cmd` in Windows PowerShell, or `./install-macos.sh` on macOS. The installers download upstream tools and need an internet connection. Allow at least 6 GiB of free space on Linux or Windows and 16 GiB for a fresh MacTeX installation on macOS. Linux uses `sudo` for missing system dependencies. Windows uses WinGet to install missing desktop apps and Python for the current user. [Repository](https://github.com/adnan343/tex-draftroom)

## Compatibility

The automatic installer targets desktop Linux on **x86-64 or ARM64** with glibc 2.35 or newer. It provides package-manager commands for APT (Debian and Ubuntu), DNF (Fedora), pacman (Arch), and Zypper (openSUSE). On other distributions and immutable desktops, install the native prerequisites and use `--skip-system-packages` or `--configure-only` as appropriate. [VS Code requirements](https://code.visualstudio.com/docs/supporting/requirements) · [Zed Linux requirements](https://zed.dev/docs/linux)

On Windows the automatic installer targets **Windows 11 x86-64** with WinGet. It installs Python 3.11 or newer and the selected editor when missing. Zed also needs a DirectX 11-compatible GPU and SumatraPDF. TeX Live defaults to `%LOCALAPPDATA%\texlive\2026`. Choose a writable ASCII-only path with `-TexDirectory` if the default path contains non-ASCII characters. [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/)

The Mac installer targets **Apple Silicon and Intel**. Zed requires **macOS 12 (Monterey) or later**. A fresh VS Code download requires **macOS 15 (Sequoia) or later**. Full MacTeX installs TeX Live 2026 system-wide. The installer uses Python 3.11–3.13 for compatibility with MacTeX 2026's bundled `minted`. [VS Code macOS support](https://code.visualstudio.com/docs/supporting/faq#_can-i-run-vs-code-on-old-macos-versions) · [Zed macOS requirements](https://zed.dev/docs/macos) · [MacTeX](https://tug.org/mactex/)

Release notes describe the verification performed for each installer.

TeX Draftroom uses `latex-workstation` as its local data directory name so it can reuse settings and launchers from earlier versions.

## Editing and previewing

Open your project folder in the editor you chose. Approve the editor's trust prompt for projects you trust, then open the main `.tex` file.

| Action | Shortcut |
| --- | --- |
| Build or refresh the PDF | Save with **Ctrl+S** on Linux or Windows, **Command+S** on macOS |
| Open the PDF tab in VS Code | **Ctrl+Alt+V** on Linux or Windows, **Command+Option+V** on macOS |
| Jump from code to the PDF in either editor | Place the cursor on a source line, then press **Ctrl+Alt+J** on Linux or Windows, or **Command+Option+J** on macOS |
| Jump from the PDF to code in VS Code | **Double-click** rendered text in LaTeX Workshop's PDF tab |
| Jump from the PDF to code on Linux | **Shift+left-click** rendered text in Okular's **Browse** mode |
| Jump from the PDF to code on Windows | **Double-click** rendered text in SumatraPDF |
| Jump from the PDF to code on macOS | **Shift+Command-click** rendered text in Skim |

Open the two-page example and build `main.tex`. In VS Code, use **LaTeX Workshop: Build LaTeX project** from the Command Palette for the first build, then open the PDF tab. Use your source shortcut on the sentence in `sections/second-page.tex` to jump to page two. Use your PDF viewer's gesture to return to the included file. [Two-page example](examples/two-page) · [LaTeX Workshop PDF viewer](https://github.com/James-Yu/LaTeX-Workshop/wiki/View)

On macOS, allow the Automation prompt if Zed asks to control Skim when you build or jump to the PDF.

### Importing an Overleaf project

Export the full project ZIP from Overleaf and open the extracted folder in your editor. Keep the original images, bibliography files, custom classes, and fonts. Select the same compiler as the Overleaf project.

| Compiler | Setting in the project's `latexmkrc` |
| --- | --- |
| pdfLaTeX | `$pdf_mode = 1;` (default) |
| XeLaTeX | `$pdf_mode = 5;` |
| LuaLaTeX | `$pdf_mode = 4;` |

Build output can vary with the TeX Live version, package revisions, and available fonts. SyncTeX uses data from the most recent build. Save after changing the source so the PDF and its source map stay in sync. [Overleaf compiler and TeX Live settings](https://docs.overleaf.com/getting-started/recompiling-your-project/selecting-a-tex-live-version-and-latex-compiler)

### Terminal builds

On desktops that read `environment.d`, the TeX commands are on your path after the next login. To build from an already open Bash or Zsh session, run these commands from your project folder:

```bash
source "${XDG_CONFIG_HOME:-$HOME/.config}/latex-workstation/env.sh"
latexmk main.tex
```

The Linux environment file is generated by the full installer. On Windows, run `latexmk main.tex` in a new terminal. On macOS, use the installed build launcher so `minted` has the selected Python on its path. Use `latexmk-vscode` in place of `latexmk` in this path if you configured VS Code.

```bash
"$HOME/Library/Application Support/latex-workstation/bin/latexmk" main.tex
```

In configuration-only mode, put the existing TeX installation on your path before setup if it is outside its usual location.

## Installation options

With VS Code, configuration-only mode requires a working TeX installation and VS Code Stable with LaTeX Workshop already installed. On Linux, make the `code` command available on your path. The installer writes to the editor's default user settings and backs up any settings file it changes.

### Linux

| Command | Behavior |
| --- | --- |
| `./install.sh --skip-system-packages` | Uses existing system dependencies. |
| `./install.sh --configure-only` | Configures the existing TeX and editor tools. For Zed, provide Texlab and Okular. |
| `./install.sh --tex-repository https://MIRROR/path/to/systems/texlive/tlnet` | Uses a specific TeX Live 2026 HTTPS mirror. You can also pass the directory of an extracted TeX Live 2026 ISO. |

For `--skip-system-packages`, provide Python 3.9 or newer, Perl with File::Find, sigtrap, and Digest::SHA, `libcrypt.so.1`, Fontconfig, Ghostscript, curl, GnuPG, tar, and xz. Zed needs Okular, the Vulkan loader, and the X11 xkbcommon library. VS Code needs its desktop runtime libraries, including GTK 3, NSS, ALSA, GBM, and xkbcommon.

The installer selects current CTAN while it serves TeX Live 2026, then uses the frozen 2026 repository when available. Rerunning it reuses a working full TeX Live installation at its target path. Configuration changes are merged with your existing settings. Original versions of changed files are backed up under `${XDG_DATA_HOME:-$HOME/.local/share}/latex-workstation/backups`. Modified editor settings are written as JSON, with their previous comments and formatting available in those backups.

### Windows

| Command | Behavior |
| --- | --- |
| `.\install-windows.cmd -ConfigureOnly` | Uses existing Python, TeX, and the selected editor's tools. For Zed, provide Texlab and SumatraPDF. |
| `.\install-windows.cmd -TexDirectory C:\texlive\2026` | Selects an alternative writable TeX Live installation root. |
| `.\install-windows.cmd -TexRepository https://MIRROR/path/to/systems/texlive/tlnet` | Selects a TeX Live 2026 HTTPS mirror. A local extracted TeX Live 2026 installer and package repository also works. |

The Windows installer records its TeX Live log under `%LOCALAPPDATA%\latex-workstation\texlive-install.log` and keeps backups of changed configuration under `%LOCALAPPDATA%\latex-workstation\backups`.

### macOS

| Command | Behavior |
| --- | --- |
| `./install-macos.sh --configure-only` | Uses existing Python 3.11–3.13, TeX, and the selected editor's tools. For Zed, provide Texlab and Skim. |

The installer looks for desktop apps in `~/Applications` and `/Applications`. For Zed it sets Skim's custom Sync editor to Zed and refreshes the PDF after a successful build. It backs up changed editor settings, latexmk defaults, and existing Skim preferences under `~/Library/Application Support/latex-workstation/backups`.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Saving produces no PDF | Open the main `.tex` file and check the build log. If your editor opened a familiar project in Restricted Mode, trust the folder. |
| The source shortcut finds no PDF location | Save and wait for the build. Keep the PDF and its `.synctex.gz` file together inside the project folder. |
| Clicking the PDF opens another editor or does nothing | In VS Code, open the LaTeX Workshop PDF tab and double-click the rendered text. In Zed's viewer, use Shift-click in Okular's **Browse** mode, double-click in SumatraPDF, or Shift+Command-click in Skim. |
| macOS builds but Skim does not respond | Open Skim once from Applications. Check **System Settings → Privacy & Security → Automation** for permission to control Skim. On Monterey, use **System Preferences → Security & Privacy → Privacy → Automation**. |
| WinGet is missing or fails to locate the apps | Install or update App Installer from Microsoft Store. The package uses the WinGet community source for the official app installers. |
| Linux TeX Live download stalls | Rerun the installer or select another 2026 mirror with `--tex-repository`. The installer log is at `${XDG_DATA_HOME:-$HOME/.local/share}/latex-workstation/texlive-install.log`. |
| Output differs from Overleaf | Compare the compiler, TeX Live version, and fonts in the project. |

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development checks and what to include in a bug report.

The installer and example are available under the [MIT License](LICENSE). Downloaded dependencies are provided separately by their upstream projects under their own licenses.

- [TeX Live installation guide](https://tug.org/texlive/acquire-netinstall.html)
- [Zed tasks and shortcuts](https://zed.dev/docs/tasks)
- [Okular inverse search](https://docs.kde.org/stable_kf6/en/okular/okular/inverse_search.html)
- [SumatraPDF LaTeX integration](https://www.sumatrapdfreader.org/docs/LaTeX-integration)
- [Skim and SyncTeX](https://skim-app.sourceforge.io/manual/SkimHelp_46.html)
