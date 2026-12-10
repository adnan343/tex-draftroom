# LaTeX Workstation

Local LaTeX on **Linux and Windows** with **Zed** and **full TeX Live 2026**. Save to rebuild the PDF, then use SyncTeX to jump between the source and the rendered document. The Linux installer configures **Okular**. The Windows installer configures **SumatraPDF**.

## Quick start

### Linux

Download `latex-workstation-linux.tar.gz` from the [latest release](https://github.com/adnan343/latex-workstation/releases/latest). In the download directory, extract and run the installer as your regular desktop user.

```bash
tar -xzf latex-workstation-linux.tar.gz
cd latex-workstation
./install.sh
```

For an integrity check, run `sha256sum latex-workstation-linux.tar.gz` and compare the result with the matching entry in `SHA256SUMS` from the release.

### Windows

Download `latex-workstation-windows.zip` from the [latest release](https://github.com/adnan343/latex-workstation/releases/latest). From the download directory, run the following in PowerShell as your regular desktop user.

```powershell
Expand-Archive -LiteralPath .\latex-workstation-windows.zip -DestinationPath .
Set-Location .\latex-workstation
.\install-windows.cmd
```

For an integrity check, run `Get-FileHash .\latex-workstation-windows.zip -Algorithm SHA256` before extracting and compare it with the matching entry in `SHA256SUMS` from the release. Close Zed and SumatraPDF before running the installer. If Zed or your terminal was already open during setup, start it again from the Start menu.

### Install from source

Clone [the repository](https://github.com/adnan343/latex-workstation) and run `./install.sh` on Linux or `.\install-windows.cmd` in Windows PowerShell. The installers download upstream tools and need an internet connection and at least 6 GiB of free disk space. Linux uses `sudo` for missing system dependencies. Windows uses WinGet to install missing desktop apps and Python for the current user.

## Compatibility

The automatic installer targets desktop Linux on **x86-64 or ARM64** with glibc 2.35 or newer and graphics support for the official Zed build. It provides package-manager commands for APT (Debian and Ubuntu), DNF (Fedora), pacman (Arch), and Zypper (openSUSE). On other distributions and immutable desktops, install the native prerequisites and use `--skip-system-packages` or `--configure-only` as appropriate. [Zed Linux requirements](https://zed.dev/docs/linux)

On Windows the automatic installer targets **Windows 11 x86-64**, with [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/) and a DirectX 11-compatible GPU for Zed. It uses Windows PowerShell to bootstrap Python 3.11 or newer, Zed, and SumatraPDF when missing. TeX Live defaults to `%LOCALAPPDATA%\texlive\2026`. Choose a writable ASCII-only path with `-TexDirectory` if the default path contains non-ASCII characters.

Linux verification covered all three LaTeX engines, Biber, `minted`, and both SyncTeX directions in an isolated Fedora profile. Windows verification details are recorded in each release's notes.

## Editing and previewing

Open your project folder in Zed. When Zed prompts you about a project you trust, choose **Trust and Continue**. Open its main `.tex` file and save it to build the PDF.

| Action | Shortcut |
| --- | --- |
| Build or refresh the PDF | **Ctrl+S** in Zed |
| Jump from code to the PDF | Click a source line in Zed, then press **Ctrl+Alt+J** |
| Jump from the PDF to code on Linux | **Shift+left-click** rendered text in Okular's **Browse** mode |
| Jump from the PDF to code on Windows | **Double-click** rendered text in SumatraPDF |

The [two-page example](examples/two-page) demonstrates both jumps. Open that folder in Zed, save `main.tex`, then jump from the sentence in `sections/second-page.tex` to page two. Shift-click it in Okular or double-click it in SumatraPDF to return to the included file.

### Importing an Overleaf project

Export the full project ZIP from Overleaf and open the extracted folder in Zed. Keep the original images, bibliography files, custom classes, and fonts. Select the same compiler as the Overleaf project.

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

The Linux environment file is generated by the full installer. The Windows installer adds TeX Live to your user Path for new terminals. Run `latexmk main.tex` in a new Windows terminal. In configuration-only mode, use the path from your existing TeX installation.

## Installation options

### Linux

| Command | Behavior |
| --- | --- |
| `./install.sh --skip-system-packages` | Uses existing system dependencies. |
| `./install.sh --configure-only` | Configures existing native builds of Zed, Texlab, and Okular with a working TeX installation. The LaTeX extension is installed on Zed's next launch if needed. |
| `./install.sh --tex-repository https://MIRROR/path/to/systems/texlive/tlnet` | Uses a specific TeX Live 2026 HTTPS mirror. You can also pass the directory of an extracted TeX Live 2026 ISO. |

For `--skip-system-packages`, provide Python 3.9 or newer, native Okular, Perl with File::Find, sigtrap, and Digest::SHA, `libcrypt.so.1`, the Vulkan loader, the X11 xkbcommon library, Fontconfig, Ghostscript, curl, GnuPG, tar, and xz.

The installer selects current CTAN while it serves TeX Live 2026, then uses the frozen 2026 repository when available. Rerunning it reuses a working full TeX Live installation at its target path. Configuration changes are merged with your existing settings. Original versions of changed files are backed up under `${XDG_DATA_HOME:-$HOME/.local/share}/latex-workstation/backups`. Modified Zed settings are written as JSON, with their previous comments and formatting available in those backups.

### Windows

| Command | Behavior |
| --- | --- |
| `.\install-windows.cmd -ConfigureOnly` | Uses existing native Zed, SumatraPDF, Python, Texlab, and TeX Live. |
| `.\install-windows.cmd -TexDirectory C:\texlive\2026` | Selects an alternative writable TeX Live installation root. |
| `.\install-windows.cmd -TexRepository https://MIRROR/path/to/systems/texlive/tlnet` | Selects a TeX Live 2026 HTTPS mirror. A local extracted TeX Live 2026 installer and package repository also works. |

The Windows installer records its TeX Live log under `%LOCALAPPDATA%\latex-workstation\texlive-install.log` and keeps backups of changed configuration under `%LOCALAPPDATA%\latex-workstation\backups`.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Saving produces no PDF | Open the main `.tex` file and check the build log. If Zed opened the project in Restricted Mode, trust the folder if you recognize it. |
| Ctrl+Alt+J finds no PDF location | Save and wait for the build. Keep the PDF and its `.synctex.gz` file together inside the project folder. |
| Clicking the PDF opens another editor or does nothing | In Okular, use **Browse** mode and Shift-click. In SumatraPDF, double-click. Close and reopen the viewer so it loads the configured inverse-search command. |
| WinGet is missing or fails to locate the apps | Install or update App Installer from Microsoft Store. The package uses the WinGet community source for the official app installers. |
| TeX Live download stalls | Rerun the installer or select another 2026 mirror with `--tex-repository`. The installer log is at `${XDG_DATA_HOME:-$HOME/.local/share}/latex-workstation/texlive-install.log`. |
| Output differs from Overleaf | Compare the compiler, TeX Live version, and fonts in the project. |

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development checks and what to include in a bug report.

The installer and example are available under the [MIT License](LICENSE). Downloaded dependencies are provided separately by their upstream projects under their own licenses.

- [TeX Live installation guide](https://tug.org/texlive/acquire-netinstall.html)
- [Zed tasks and shortcuts](https://zed.dev/docs/tasks)
- [Okular inverse search](https://docs.kde.org/stable_kf6/en/okular/okular/inverse_search.html)
- [SumatraPDF LaTeX integration](https://www.sumatrapdfreader.org/docs/LaTeX-integration)
