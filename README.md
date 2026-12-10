# TeX Draftroom

Write and compile LaTeX locally on **Linux, Windows, and macOS** with **Zed** and **full TeX Live 2026**. Save to rebuild the PDF, then use SyncTeX to jump between the source and the rendered document. The installers configure **Okular** on Linux, **SumatraPDF** on Windows, and **Skim** on macOS.

## Quick start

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

For an integrity check, run `Get-FileHash .\tex-draftroom-windows.zip -Algorithm SHA256` before extracting and compare it with the matching entry in `SHA256SUMS` from the release. Close Zed and SumatraPDF before running the installer. If Zed or your terminal was already open during setup, start it again from the Start menu.

### macOS

Download `tex-draftroom-macos.tar.gz` from the [latest release](https://github.com/adnan343/tex-draftroom/releases/latest). Quit Zed and Skim if they are open. From your download directory, run these commands in Terminal using your normal macOS account.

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

The automatic installer targets desktop Linux on **x86-64 or ARM64** with glibc 2.35 or newer and graphics support for the official Zed build. It provides package-manager commands for APT (Debian and Ubuntu), DNF (Fedora), pacman (Arch), and Zypper (openSUSE). On other distributions and immutable desktops, install the native prerequisites and use `--skip-system-packages` or `--configure-only` as appropriate. [Zed Linux requirements](https://zed.dev/docs/linux)

On Windows the automatic installer targets **Windows 11 x86-64**, with [WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/) and a DirectX 11-compatible GPU for Zed. It uses Windows PowerShell to bootstrap Python 3.11 or newer, Zed, and SumatraPDF when missing. TeX Live defaults to `%LOCALAPPDATA%\texlive\2026`. Choose a writable ASCII-only path with `-TexDirectory` if the default path contains non-ASCII characters.

The Mac installer targets **macOS 12 (Monterey) or later** on **Apple Silicon and Intel**. Full MacTeX installs TeX Live 2026 system-wide. The installer uses Python 3.11–3.13 for compatibility with MacTeX 2026's bundled `minted`. [Zed macOS requirements](https://zed.dev/docs/macos) · [MacTeX](https://tug.org/mactex/)

Release notes describe the verification performed for each installer.

TeX Draftroom uses `latex-workstation` as its local data directory name so it can reuse settings and launchers from earlier versions.

## Editing and previewing

Open your project folder in Zed. When Zed prompts you about a project you trust, choose **Trust and Continue**. Open its main `.tex` file and save it to build the PDF.

| Action | Shortcut |
| --- | --- |
| Build or refresh the PDF | **Ctrl+S** on Linux or Windows, **Command+S** on macOS |
| Jump from code to the PDF | Click a source line in Zed, then press **Ctrl+Alt+J** on Linux or Windows, or **Command+Option+J** on macOS |
| Jump from the PDF to code on Linux | **Shift+left-click** rendered text in Okular's **Browse** mode |
| Jump from the PDF to code on Windows | **Double-click** rendered text in SumatraPDF |
| Jump from the PDF to code on macOS | **Shift+Command-click** rendered text in Skim |

Open the two-page example in Zed, save `main.tex`, then use your source shortcut on the sentence in `sections/second-page.tex` to jump to page two. Use your PDF viewer's gesture to return to the included file. [Two-page example](examples/two-page)

On macOS, allow the Automation prompt if Zed asks to control Skim when you build or jump to the PDF.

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

The Linux environment file is generated by the full installer. On Windows, run `latexmk main.tex` in a new terminal. On macOS, use the same build launcher as Zed so `minted` has the selected Python on its path.

```bash
"$HOME/Library/Application Support/latex-workstation/bin/latexmk" main.tex
```

In configuration-only mode, put the existing TeX installation on your path before setup if it is outside its usual location.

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

### macOS

| Command | Behavior |
| --- | --- |
| `./install-macos.sh --configure-only` | Uses existing Python 3.11–3.13, Zed, Skim, Texlab, and TeX. The LaTeX extension installs on Zed's next launch if needed. |

The installer looks for Zed and Skim in `~/Applications` and `/Applications`. It sets Skim's custom Sync editor to Zed and refreshes the PDF after a successful build. It backs up changed Zed settings, latexmk defaults, and existing Skim preferences under `~/Library/Application Support/latex-workstation/backups`.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Saving produces no PDF | Open the main `.tex` file and check the build log. If Zed opened the project in Restricted Mode, trust the folder if you recognize it. |
| The source shortcut finds no PDF location | Save and wait for the build. Keep the PDF and its `.synctex.gz` file together inside the project folder. |
| Clicking the PDF opens another editor or does nothing | Use Shift-click in Okular's **Browse** mode, double-click in SumatraPDF, or Shift+Command-click in Skim. Quit and reopen the viewer so it loads the configured inverse-search command. |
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
