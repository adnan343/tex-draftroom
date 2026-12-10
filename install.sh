#!/usr/bin/env bash
set -euo pipefail

package_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

if [[ "${1:-}" == --help || "${1:-}" == -h ]]; then
    cat <<'EOF'
Usage: ./install.sh [--editor zed|vscode] [--skip-system-packages] [--tex-repository URL_OR_DIRECTORY]
       ./install.sh --configure-only [--editor zed|vscode]

Installs full TeX Live 2026 and your choice of editor. Run as your desktop
user. The installer uses sudo for system dependencies when needed.

--editor                Skip the terminal menu. Unattended runs default to Zed.
--skip-system-packages  Use software and libraries you have already installed.
--tex-repository        Override the official TeX Live 2026 repository.
--configure-only        Configure the existing tools for the selected editor.
EOF
    exit
fi

if (( EUID == 0 )); then
    printf '%s\n' 'Run this installer as your regular desktop user, without sudo.' >&2
    exit 1
fi
if [[ "$(uname -s)" != Linux ]]; then
    printf '%s\n' 'This installer is for Linux desktop systems.' >&2
    exit 1
fi

source "$package_dir/bin/choose-editor.sh"
editor=$(prompt_for_editor "$@")
if [[ -n "$editor" ]]; then
    set -- --editor "$editor" "$@"
fi

# Desktop distributions normally ship Python. Bootstrap it on minimal installations
# using the same package managers supported by the main installer.
if ! command -v python3 >/dev/null; then
    if [[ " $* " == *" --skip-system-packages "* || " $* " == *" --configure-only "* ]]; then
        printf '%s\n' 'Install Python 3.9 or later before running this option.' >&2
        exit 1
    fi
    if command -v apt-get >/dev/null; then
        sudo apt-get update
        sudo apt-get install -y python3
    elif command -v dnf >/dev/null; then
        sudo dnf install -y python3
    elif command -v pacman >/dev/null; then
        sudo pacman -S --needed python
    elif command -v zypper >/dev/null; then
        sudo zypper install -y python3
    else
        printf '%s\n' 'Install Python 3.9 or later with your distribution package manager.' >&2
        exit 1
    fi
fi
exec python3 "$package_dir/setup.py" "$@"
