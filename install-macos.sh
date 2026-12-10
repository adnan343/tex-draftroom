#!/bin/bash
set -euo pipefail

usage() {
    echo "Usage: ./install-macos.sh [--editor zed|vscode] [--configure-only]"
    echo "Choose an editor in the terminal or pass --editor to skip the menu."
    echo "Unattended runs default to Zed."
}

configure_only=false
validate_arguments() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            -h|--help) usage; exit 0 ;;
            --configure-only) configure_only=true ;;
            --editor)
                [[ "${2:-}" == zed || "${2:-}" == vscode ]] || return 1
                shift
                ;;
            --editor=zed|--editor=vscode) ;;
            *) return 1 ;;
        esac
        shift
    done
}
if ! validate_arguments "$@"; then
    usage >&2
    exit 2
fi
if [[ $(uname -s) != Darwin || $EUID -eq 0 ]]; then
    echo "Run this installer on macOS as your regular desktop user." >&2
    exit 1
fi
macos_version=$(/usr/bin/sw_vers -productVersion)
if (( ${macos_version%%.*} < 12 )); then
    echo "TeX Draftroom requires macOS 12 (Monterey) or later." >&2
    exit 1
fi

package_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
source "$package_dir/bin/choose-editor.sh"
editor=$(prompt_for_editor "$@")
if [[ -n "$editor" ]]; then
    set -- --editor "$editor" "$@"
fi
framework_python=/Library/Frameworks/Python.framework/Versions/3.13/bin/python3.13

find_python() {
    local candidate
    for candidate in "$framework_python" python3.13 python3.12 python3.11 \
        /opt/homebrew/bin/python3.13 /usr/local/bin/python3.13 python3; do
        candidate=$(command -v -- "$candidate") || continue
        # The Apple stub can prompt to install Xcode Command Line Tools.
        [[ "$candidate" != /usr/bin/python3 ]] || continue
        if "$candidate" -c 'import sys; sys.exit(not (3, 11) <= sys.version_info[:2] <= (3, 13))' 2>/dev/null; then
            echo "$candidate"
            return 0
        fi
    done
    return 1
}

if ! python_bin=$(find_python); then
    if "$configure_only"; then
        echo "Install Python 3.11, 3.12, or 3.13 before using --configure-only." >&2
        exit 1
    fi
    staging=$(mktemp -d "${TMPDIR:-/tmp}/latex-workstation-python.XXXXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    pkg="$staging/python-3.13.17-macos11.pkg"
    echo "Downloading the signed universal Python 3.13 installer."
    /usr/bin/curl --fail --location --retry 2 --connect-timeout 15 \
        --proto '=https' --proto-redir '=https' --output "$pkg" \
        https://www.python.org/ftp/python/3.13.17/python-3.13.17-macos11.pkg
    printf '%s  %s\n' 3053592af66128269efab37fe7851a4894920b27c442aeec99ce4d34d17c07e3 "$pkg" |
        /usr/bin/shasum -a 256 -c -
    /usr/sbin/spctl --assess --type install --verbose "$pkg"
    /usr/bin/sudo /usr/sbin/installer -pkg "$pkg" -target /
    python_bin="$framework_python"
    rm -rf -- "$staging"
    trap - EXIT
fi

exec "$python_bin" "$package_dir/macos/setup_macos.py" "$@"
