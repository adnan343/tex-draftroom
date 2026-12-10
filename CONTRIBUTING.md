# Contributing

For an installation or navigation bug, include the operating system and version, CPU architecture, editor and PDF viewer versions, the installer command you ran, and the relevant error output. Use a small example project or a snippet that reproduces the problem. Review logs for private filenames or project data before posting.

## Check a change locally

Run from the repository root:

```bash
bash -n install.sh
python3 -m py_compile setup.py bin/latex-jump-to-pdf
./install.sh --help
```

With native Zed, Texlab, Okular, and a working TeX installation, use a temporary configuration to run the bundled smoke test:

```bash
test_profile="$(mktemp -d)"
XDG_CONFIG_HOME="$test_profile/config" \
XDG_DATA_HOME="$test_profile/data" \
XDG_CACHE_HOME="$test_profile/cache" \
./install.sh --configure-only --editor zed
```

For editor changes, try the [two-page example](examples/two-page) and verify build-on-save, Ctrl+Alt+J, and the viewer’s inverse-search gesture. For system dependency changes, record the distro and version used for verification.

For VS Code, install LaTeX Workshop in the test profile, then run the same configuration check with `--editor vscode` or `-Editor vscode` on Windows. Open the PDF using LaTeX Workshop and verify a double-click returns to the included source file.

Keep the installer independent of machine-specific paths. Use upstream sources for software downloads and keep private documents, caches, and build outputs out of commits.

## Check Windows changes

From a Windows checkout, run `py -3 -m py_compile setup.py windows/setup_windows.py bin/latex-jump-to-pdf` and `.\install-windows.cmd -Help`. With the required tools already installed, use `.\install-windows.cmd -ConfigureOnly` from a disposable Windows user profile. Verify build-on-save, Ctrl+Alt+J to SumatraPDF, and double-click to Zed.

## Check macOS changes

Run `bash -n install-macos.sh`, `python3 -m py_compile setup.py macos/setup_macos.py bin/latex-jump-to-pdf`, and `./install-macos.sh --help`. With native tools already installed, run `./install-macos.sh --configure-only` in a disposable macOS account. Open the two-page example in Zed and verify build-on-save, Command+Option+J to Skim, and Shift+Command-click back to the included source in Zed.
