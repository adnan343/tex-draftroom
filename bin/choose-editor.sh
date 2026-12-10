# Print the selection for the installer and show the menu on the terminal.
prompt_for_editor() {
    local argument choice
    for argument in "$@"; do
        case "$argument" in
            --editor|--editor=*|-h|--help) return 0 ;;
        esac
    done
    if [[ ! -t 0 ]]; then
        return 0
    fi

    printf '%s\n' 'Choose an editor' '  1) VS Code' '  2) Zed' >&2
    while true; do
        printf 'Enter 1 or 2: ' >&2
        if ! read -r choice; then
            printf '\nInstallation cancelled.\n' >&2
            return 1
        fi
        case "$choice" in
            1) printf '%s\n' vscode; return 0 ;;
            2) printf '%s\n' zed; return 0 ;;
            *) printf '%s\n' 'Please enter 1 for VS Code or 2 for Zed.' >&2 ;;
        esac
    done
}
