# Contributing

For an installation or navigation bug, include the distribution and release, CPU architecture, Zed and Okular versions, the installer command you ran, and the relevant error output. Use a small example project or a snippet that reproduces the problem. Review logs for private filenames or project data before posting.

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
./install.sh --configure-only
```

For editor changes, try the [two-page example](examples/two-page) and verify build-on-save, Ctrl+Alt+J, and Okular Shift-click. For system dependency changes, record the distro and version used for verification.

Keep the installer independent of machine-specific paths. Use upstream sources for software downloads and keep private documents, caches, and build outputs out of commits.
