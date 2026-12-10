#!/usr/bin/env python3
"""Install and configure TeX Draftroom on Linux for the current user."""

import argparse
import ctypes
import hashlib
import json
import os
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile
from copy import deepcopy
from pathlib import Path, PurePosixPath
from xml.sax.saxutils import escape

PACKAGE = Path(__file__).resolve().parent
YEAR = "2026"
TEXLAB_VERSION = "5.26.0"
EXTENSION_VERSION = "0.2.3"
VSCODE_EXTENSION = "james-yu.latex-workshop"
VSCODE_RECIPE = "TeX Draftroom (latexmk)"
CTAN = "https://mirror.ctan.org/systems/texlive/tlnet"
HISTORIC = f"https://ftp.math.utah.edu/pub/tex/historic/systems/texlive/{YEAR}"
HOME_DIR = Path.home()
USER_BIN = HOME_DIR / ".local/bin"
if os.name == "nt":
    CONFIG = Path(os.environ["APPDATA"])
    DATA = Path(os.environ["LOCALAPPDATA"])
elif sys.platform == "darwin":
    CONFIG = HOME_DIR / ".config"
    DATA = HOME_DIR / "Library/Application Support"
else:
    CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or HOME_DIR / ".config")
    DATA = Path(os.environ.get("XDG_DATA_HOME") or HOME_DIR / ".local/share")
STATE = DATA / "latex-workstation"
TASK_NAME = "LaTeX: Jump to PDF"
LATEX_EDITOR = (
    "Editor && mode == full && "
    "(extension == tex || extension == latex || extension == sty || extension == cls || extension == ltx)"
)
SYSTEM_PACKAGES = {
    "apt-get": [
        "ca-certificates", "curl", "perl", "gnupg", "xz-utils", "fontconfig",
        "ghostscript", "libcrypt1", "libvulkan1", "libxkbcommon-x11-0", "okular",
    ],
    "dnf": [
        "ca-certificates", "curl", "perl", "perl-File-Find", "perl-sigtrap",
        "gnupg2", "xz", "fontconfig", "ghostscript", "libxcrypt-compat",
        "vulkan-loader", "libxkbcommon-x11", "okular",
    ],
    "pacman": [
        "ca-certificates", "curl", "perl", "gnupg", "xz", "fontconfig",
        "ghostscript", "libxcrypt-compat", "vulkan-icd-loader", "libxkbcommon-x11", "okular",
    ],
    "zypper": [
        "ca-certificates", "curl", "perl", "gpg2", "xz", "fontconfig",
        "ghostscript", "libcrypt.so.1()(64bit)", "libvulkan1", "libxkbcommon-x11-0", "okular",
    ],
}
ZED_PACKAGES = {"okular", "libvulkan1", "libxkbcommon-x11-0", "vulkan-loader", "libxkbcommon-x11"}
VSCODE_PACKAGES = {
    "apt-get": ["libgtk-3-0", "libnss3", "libasound2", "libgbm1", "libxkbcommon0"],
    "dnf": ["gtk3", "nss", "alsa-lib", "mesa-libgbm", "libxkbcommon"],
    "pacman": ["gtk3", "nss", "alsa-lib", "mesa", "libxkbcommon"],
    "zypper": ["libgtk-3-0", "mozilla-nss", "libasound2", "libgbm1", "libxkbcommon0"],
}


def choose_editor(editor):
    if editor or not sys.stdin.isatty():
        return editor or "zed"
    while True:
        try:
            answer = input("Choose an editor [1] Zed (default)  [2] VS Code: ").strip()
        except EOFError:
            return "zed"
        if answer in ("", "1", "2"):
            return "vscode" if answer == "2" else "zed"
        print("Enter 1 or 2.", file=sys.stderr)


def executable(name):
    candidate = USER_BIN / name
    if candidate.is_file() and os.access(candidate, os.X_OK):
        return candidate
    installed = shutil.which(name)
    if installed:
        return Path(installed).absolute()
    raise RuntimeError(f"{name} is missing. Install it or run the full installer.")


def command_output(*args, env=None, cwd=None):
    return subprocess.check_output(args, env=env, cwd=cwd, text=True, stderr=subprocess.STDOUT)


def system_dependencies(skip, editor):
    commands = ["curl", "perl", "gpg", "tar", "xz", "fc-cache", "gs"]
    libraries = ["libcrypt.so.1"]
    if editor == "zed":
        commands.append("okular")
        libraries.extend(("libvulkan.so.1", "libxkbcommon-x11.so.0"))
    else:
        libraries.extend(("libgtk-3.so.0", "libnss3.so", "libasound.so.2", "libgbm.so.1", "libxkbcommon.so.0"))
    needed = [name for name in commands
              if not shutil.which(name)]
    if "perl" not in needed:
        result = subprocess.run(
            ["perl", "-MFile::Find", "-Msigtrap", "-MDigest::SHA", "-e", "0"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        if result.returncode:
            needed.append("Perl File::Find, sigtrap and Digest::SHA")
    for library in libraries:
        try:
            ctypes.CDLL(library)
        except OSError:
            needed.append(library)
    if not needed:
        return
    if skip:
        raise RuntimeError("Missing system dependencies: " + ", ".join(needed))
    manager = next((name for name in SYSTEM_PACKAGES if shutil.which(name)), None)
    if manager is None:
        raise RuntimeError("Install the system dependencies for your distribution: " + ", ".join(needed))
    subprocess.run(["sudo", "-v"], check=True)
    print("Installing desktop and TeX dependencies with the distribution package manager.", flush=True)
    if manager == "apt-get":
        subprocess.run(["sudo", "apt-get", "update"], check=True)
    install = {
        "apt-get": ["install", "-y"],
        "dnf": ["install", "-y"],
        "pacman": ["-S", "--needed"],
        "zypper": ["install", "-y"],
    }[manager]
    packages = SYSTEM_PACKAGES[manager]
    if editor == "vscode":
        vscode_packages = VSCODE_PACKAGES[manager].copy()
        if manager == "apt-get":
            for index, package in enumerate(vscode_packages):
                if package in ("libgtk-3-0", "libasound2"):
                    renamed = package + "t64"
                    result = subprocess.run(["apt-cache", "show", renamed], capture_output=True, text=True)
                    if f"Package: {renamed}\n" in result.stdout:
                        vscode_packages[index] = renamed
        packages = [package for package in packages if package not in ZED_PACKAGES] + vscode_packages
    subprocess.run(["sudo", manager, *install, *packages], check=True)
    system_dependencies(True, editor)


def fetch(url, target, *, timeout=240):
    subprocess.run([
        "curl", "--fail", "--location", "--silent", "--show-error", "--retry", "2",
        "--connect-timeout", "15", "--max-time", str(timeout),
        "--proto", "=https", "--proto-redir", "=https", "--output", str(target), url,
    ], check=True)


def vscode_download(platform_name, folder):
    metadata = folder / "vscode-release.json"
    fetch(f"https://update.code.visualstudio.com/api/update/{platform_name}/stable/latest", metadata)
    release = json.loads(metadata.read_text())
    url, checksum = release.get("url", ""), release.get("sha256hash", "")
    if not url.startswith("https://") or not re.fullmatch(r"[0-9a-f]{64}", checksum):
        raise RuntimeError("Could not verify the VS Code download from Microsoft.")
    return url, checksum


def extract_archive(archive, target):
    """Unpack upstream installer and extension archives containing files and directories."""
    with tarfile.open(archive, "r:*") as payload:
        for item in payload.getmembers():
            path = PurePosixPath(item.name)
            if path.is_absolute() or ".." in path.parts or not (item.isdir() or item.isfile()):
                raise RuntimeError(f"Unexpected entry in {archive.name}: {item.name}")
            destination = target.joinpath(*path.parts)
            if item.isdir():
                destination.mkdir(exist_ok=True, parents=True)
            else:
                destination.parent.mkdir(exist_ok=True, parents=True)
                with payload.extractfile(item) as source, destination.open("wb") as output:
                    shutil.copyfileobj(source, output)
                destination.chmod(0o755 if item.mode & 0o111 else 0o644)


def latex_installer(repo, folder, custom):
    if repo and not repo.startswith("https://"):
        local = Path(repo).expanduser().resolve()
        if not (local / "install-tl").is_file():
            raise RuntimeError("A local TeX repository must contain install-tl at its root.")
        release = local / "release-texlive.txt"
        if not release.is_file() or not re.search(rf"\bversion {YEAR}\b", release.read_text()):
            raise RuntimeError(f"The local repository must contain TeX Live {YEAR}.")
        return local / "install-tl", str(local)
    initial_repo = repo or CTAN
    sources = [(initial_repo, initial_repo.rstrip("/"))]
    if not custom:
        sources.append((f"{HISTORIC}/tlnet-final", HISTORIC))
    for package_repo, source in sources:
        archive = folder / "install-tl.tar.gz"
        manifest = folder / "install-tl.sha512"
        try:
            fetch(f"{source}/install-tl-unx.tar.gz", archive)
            fetch(f"{source}/install-tl-unx.tar.gz.sha512", manifest)
        except subprocess.CalledProcessError:
            if custom:
                raise
            continue
        fields = manifest.read_text(encoding="ascii").split()
        actual = hashlib.sha512(archive.read_bytes()).hexdigest()
        if not fields or actual != fields[0].lower():
            raise RuntimeError("The TeX Live installer failed the published SHA-512 check.")
        with tempfile.TemporaryDirectory(dir=folder) as unpacked:
            unpacked = Path(unpacked)
            extract_archive(archive, unpacked)
            entries = list(unpacked.glob("install-tl-*/install-tl"))
            if len(entries) != 1:
                raise RuntimeError("The archive does not contain the expected TeX Live installer.")
            info = (entries[0].parent / "release-texlive.txt").read_text()
            if not re.search(rf"\bversion {YEAR}\b", info):
                if custom:
                    raise RuntimeError(f"The selected TeX repository does not supply TeX Live {YEAR}.")
                continue
            target = folder / "tex-installer"
            shutil.move(entries[0].parent, target)
            return target / "install-tl", package_repo
    raise RuntimeError(
        f"Could not locate the TeX Live {YEAR} installer. Use --tex-repository with a working HTTPS mirror "
        "or a locally extracted TeX Live image."
    )


def tex_environment(tex_bin):
    return {**os.environ, "PATH": os.pathsep.join(map(str, (tex_bin, USER_BIN, os.environ.get("PATH", ""))))}


def install_tex(arch, repo, folder):
    destination = DATA / "texlive" / YEAR
    tex_bin = destination / "bin" / f"{arch}-linux"
    env = tex_environment(tex_bin)
    pending = STATE / "tex-install.pending"
    if pending.exists() and pending.read_text().strip() != str(destination):
        raise RuntimeError(f"An unfinished install is recorded in {pending}.")
    if (tex_bin / "tlmgr").is_file():
        result = subprocess.run([tex_bin / "tlmgr", "info", "--only-installed", "scheme-full"],
                                env=env, capture_output=True, text=True)
        if result.returncode == 0 and re.search(r"(?m)^installed:\s+Yes$", result.stdout):
            if f"TeX Live {YEAR}" in command_output(tex_bin / "pdflatex", "--version", env=env):
                print(f"Using the full TeX Live installation in {destination}.", flush=True)
                return tex_bin
    if destination.exists() and not pending.exists():
        raise RuntimeError(
            f"{destination} already exists and could not be verified as full TeX Live {YEAR}. "
            "Use --configure-only with a working toolchain, or move that directory out of the way."
        )
    destination.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(destination.parent).free < 6 * 1024**3:
        raise RuntimeError(f"Allow at least 6 GiB of free space in {destination.parent}.")
    installer, mirror = latex_installer(repo, folder, bool(repo))
    profile = folder / "texlive.profile"
    profile.write_text(
        f"selected_scheme scheme-full\nTEXDIR {destination}\n"
        f"TEXMFLOCAL {destination.parent / 'texmf-local'}\n"
        f"binary_{arch}-linux 1\n"
        "instopt_adjustrepo 0\ntlpdbopt_install_docfiles 0\ntlpdbopt_install_srcfiles 0\n"
    )
    pending.write_text(f"{destination}\n")
    log = STATE / "texlive-install.log"
    print(f"Installing TeX Live {YEAR}, full runtime collection. Detailed log: {log}", flush=True)
    subprocess.run([
        "perl", installer, "--profile", profile, "--repository", mirror, "--logfile", log,
    ], env={**env, "TEXLIVE_PREFETCH": os.environ.get("TEXLIVE_PREFETCH", "16")}, check=True)
    return tex_bin


def install_zed(folder):
    try:
        return executable("zed")
    except RuntimeError:
        script = folder / "install-zed.sh"
        fetch("https://zed.dev/install.sh", script)
        subprocess.run(["sh", script], check=True)
        return executable("zed")


def install_vscode(arch, folder, configure_only):
    try:
        return executable("code")
    except RuntimeError:
        if configure_only:
            raise RuntimeError("Install VS Code and make its code command available on PATH.")

    target = STATE / "vscode"
    cli = target / "bin/code"
    if not cli.is_file():
        if target.exists():
            raise RuntimeError(f"VS Code's installation directory already exists at {target}.")
        platform_name = "linux-x64" if arch == "x86_64" else "linux-arm64"
        url, checksum = vscode_download(platform_name, folder)
        archive = folder / "vscode.tar.gz"
        print("Downloading VS Code from Microsoft.", flush=True)
        fetch(url, archive, timeout=1200)
        digest = hashlib.sha256()
        with archive.open("rb") as payload:
            for chunk in iter(lambda: payload.read(1024 * 1024), b""):
                digest.update(chunk)
        if digest.hexdigest() != checksum:
            raise RuntimeError("The VS Code download failed its published SHA-256 check.")
        unpacked = folder / "vscode"
        unpacked.mkdir()
        extract_archive(archive, unpacked)
        app = next(unpacked.glob("VSCode-linux-*"), None)
        if app is None or not os.access(app / "bin/code", os.X_OK):
            raise RuntimeError("The VS Code archive is missing the Code CLI.")
        command_output(app / "bin/code", "--version")
        app.rename(target)

    write_file(USER_BIN / "code", f'#!/bin/sh\nexec {shlex.quote(str(cli))} "$@"\n', mode=0o755)
    # Escape the desktop-entry value and its quoted Exec argument.
    desktop_cli = str(cli).replace("%", "%%").translate(str.maketrans({c: "\\" + c for c in '\\"$`'}))
    desktop_cli = desktop_cli.replace("\\", "\\\\")
    icon = str(target / "resources/app/resources/linux/code.png").replace("\\", "\\\\")
    write_file(DATA / "applications/tex-draftroom-code.desktop",
               f'[Desktop Entry]\nType=Application\nName=Visual Studio Code\nExec="{desktop_cli}" %F\n'
               f'Icon={icon}\nCategories=Development;IDE;\n')
    return cli


def install_texlab(arch, folder, *, windows=False, macos=False, configure_only=False):
    executable_name = "texlab.exe" if windows else "texlab"
    target = STATE / "bin" / executable_name
    try:
        existing = target if target.is_file() else executable(executable_name)
        command_output(existing, "--version")
        return existing
    except (RuntimeError, subprocess.CalledProcessError, OSError):
        if configure_only:
            raise RuntimeError("Install a working Texlab before using the configuration-only option.")

    metadata = folder / "texlab-release.json"
    fetch(f"https://api.github.com/repos/latex-lsp/texlab/releases/tags/v{TEXLAB_VERSION}", metadata)
    platform_name = "windows.zip" if windows else "macos.tar.gz" if macos else "linux.tar.gz"
    name = f"texlab-{arch}-{platform_name}"
    asset = next((entry for entry in json.loads(metadata.read_text())["assets"]
                  if entry["name"] == name), None)
    if asset is None or not re.fullmatch(r"sha256:[0-9a-f]{64}", asset.get("digest") or ""):
        raise RuntimeError(f"Could not verify the upstream checksum for {name}.")
    archive = folder / name
    fetch(f"https://github.com/latex-lsp/texlab/releases/download/v{TEXLAB_VERSION}/{name}", archive)
    if "sha256:" + hashlib.sha256(archive.read_bytes()).hexdigest() != asset["digest"]:
        raise RuntimeError("The Texlab download failed the published SHA-256 check.")
    if windows:
        with zipfile.ZipFile(archive) as payload:
            write_file(target, payload.read(executable_name), mode=0o755)
    else:
        with tarfile.open(archive, "r:gz") as payload:
            entry = payload.getmember(executable_name)
            if not entry.isfile():
                raise RuntimeError("The Texlab archive does not contain the expected executable.")
            with payload.extractfile(entry) as data:
                write_file(target, data.read(), mode=0o755)
    command_output(target, "--version")
    return target


def install_extension(folder):
    zed_directory = "Zed" if sys.platform == "darwin" else "zed"
    installed = DATA / zed_directory / "extensions/installed"
    target = installed / "latex"

    def valid(extension):
        manifest = extension / "extension.toml"
        return ((extension / "extension.wasm").is_file() and manifest.is_file()
                and re.search(r'(?m)^id\s*=\s*"latex"\s*$', manifest.read_text()))

    if target.exists():
        if not valid(target):
            raise RuntimeError(f"Zed's existing LaTeX extension could not be verified in {target}.")
        return
    archive = folder / "zed-latex.tar.gz"
    try:
        fetch(
            f"https://api.zed.dev/extensions/latex/{EXTENSION_VERSION}/download"
            f"?max_schema_version=1&download_nonce={time.time_ns()}",
            archive,
        )
    except subprocess.CalledProcessError:
        print("Zed will download the LaTeX extension on first launch.", file=sys.stderr)
        return
    installed.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".latex-", dir=installed) as temporary:
        payload = Path(temporary) / "extension"
        payload.mkdir()
        extract_archive(archive, payload)
        if not valid(payload):
            raise RuntimeError("Zed's LaTeX extension archive failed validation.")
        payload.rename(target)


def write_file(path, content, mode=0o644, backup=False):
    if isinstance(content, str):
        content = content.encode()
    if path.exists():
        previous = path.read_bytes()
        if content == previous:
            return False
        mode = path.stat().st_mode & 0o777
        if backup:
            BACKUPS.mkdir(mode=0o700, parents=True, exist_ok=True)
            key = path.relative_to(CONFIG).as_posix().replace("/", "__") if path.is_relative_to(CONFIG) else path.name
            (BACKUPS / key).write_bytes(previous)
            (BACKUPS / key).chmod(0o600)
    destination = path.resolve(strict=True) if path.is_symlink() else path
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as output:
        temporary = Path(output.name)
        output.write(content)
    try:
        temporary.chmod(mode)
        temporary.replace(destination)
    finally:
        temporary.unlink(missing_ok=True)
    return True


JSON_STRING = r'"(?:[^"\\]|\\.)*"'
JSON_COMMENTS = re.compile(JSON_STRING + r"|//[^\n]*|/\*[\s\S]*?\*/")
TRAILING_COMMAS = re.compile(JSON_STRING + r"|,(?=\s*[}\]])")
BACKUPS = STATE / "backups" / f"{time.strftime('%Y%m%d-%H%M%S')}-{os.getpid()}"


def load_jsonc(path, expected):
    if not path.exists():
        return expected()
    source = path.read_text(encoding="utf-8-sig")
    source = JSON_COMMENTS.sub(
        lambda item: item[0] if item[0].startswith('"') else "\n" * item[0].count("\n"),
        source,
    )
    source = TRAILING_COMMAS.sub(lambda item: "" if item[0] == "," else item[0], source)
    try:
        value = json.loads(source)
    except ValueError as error:
        raise RuntimeError(f"Could not parse {path}: {error}") from error
    if not isinstance(value, expected):
        raise RuntimeError(f"Unexpected top-level format in {path}.")
    return value


def update_settings(target, changes):
    for key, value in changes.items():
        if isinstance(value, dict) and isinstance(target.get(key), dict):
            update_settings(target[key], value)
        else:
            target[key] = value


def save_json_when_changed(path, previous, replacement):
    if previous != replacement:
        write_file(path, json.dumps(replacement, indent=2, ensure_ascii=False) + "\n",
                   mode=0o600, backup=True)


def configure_vscode(code, latexmk, synctex, configure_only, *, tool_env=None):
    directory = (DATA if sys.platform == "darwin" else CONFIG) / "Code/User"
    settings_path = directory / "settings.json"
    original = load_jsonc(settings_path, dict)
    result = subprocess.run([code, "--locate-extension", VSCODE_EXTENSION], capture_output=True, text=True)
    extension = result.stdout.strip()
    if result.returncode or not extension:
        if configure_only:
            raise RuntimeError("Install the LaTeX Workshop extension in VS Code before using configuration-only mode.")
        subprocess.run([code, "--install-extension", VSCODE_EXTENSION], check=True)
        extension = command_output(code, "--locate-extension", VSCODE_EXTENSION).strip()
    manifest = Path(extension) / "package.json"
    if not extension or not manifest.is_file():
        raise RuntimeError("VS Code could not locate the installed LaTeX Workshop extension.")
    defaults = json.loads(manifest.read_text(encoding="utf-8"))["contributes"]["configuration"]
    groups = defaults if isinstance(defaults, list) else [defaults]
    default_settings = {key: setting for group in groups for key, setting in group["properties"].items()}
    settings = deepcopy(original)
    tool = {
        "name": VSCODE_RECIPE,
        "command": str(latexmk),
        "args": ["-cd", "-synctex=1", "-interaction=nonstopmode", "-file-line-error",
                 "-recorder", "-outdir=%OUTDIR%", "-auxdir=%AUXDIR%", "%DOC%"],
    }
    if tool_env:
        tool["env"] = tool_env
    recipe = {"name": VSCODE_RECIPE, "tools": [VSCODE_RECIPE]}
    for key, item in (("latex-workshop.latex.tools", tool), ("latex-workshop.latex.recipes", recipe)):
        entries = settings.get(key, default_settings[key]["default"])
        if not isinstance(entries, list):
            raise RuntimeError(f"Expected a list for {key} in {settings_path}.")
        settings[key] = [item, *(entry for entry in entries
                                 if not isinstance(entry, dict) or entry.get("name") != VSCODE_RECIPE)]
    settings.update({
        "latex-workshop.latex.autoBuild.run": "onSave",
        "latex-workshop.latex.recipe.default": VSCODE_RECIPE,
        "latex-workshop.synctex.path": str(synctex),
        "latex-workshop.synctex.afterBuild.enabled": True,
        "latex-workshop.view.pdf.viewer": "tab",
        "latex-workshop.view.pdf.internal.synctex.keybinding": "double-click",
    })
    save_json_when_changed(settings_path, original, settings)


def print_vscode_help():
    modifier = "Command+Option" if sys.platform == "darwin" else "Ctrl+Alt"
    print(f"Ready in VS Code: save to build, {modifier}+V to open the PDF, {modifier}+J to jump from source.")
    print("Double-click rendered text in the VS Code PDF tab to jump back to the source.")


def configure_zed(latexmk, texlab, viewer, viewer_args, task, *, shortcut="ctrl-alt-j"):
    directory = CONFIG / "zed"
    settings_path = directory / "settings.json"
    tasks_path = directory / "tasks.json"
    keymap_path = directory / "keymap.json"
    original_settings = load_jsonc(settings_path, dict)
    original_tasks = load_jsonc(tasks_path, list)
    original_keymap = load_jsonc(keymap_path, list)

    settings = deepcopy(original_settings)
    changes = {
        "auto_install_extensions": {"latex": True},
        "lsp": {"texlab": {
            "binary": {"path": str(texlab)},
            "settings": {"texlab": {
                "build": {
                    "executable": str(latexmk),
                    "args": ["-cd", "-synctex=1", "-interaction=nonstopmode", "-recorder", "%f"],
                    "onSave": True,
                    "forwardSearchAfter": True,
                },
                "forwardSearch": {
                    "executable": str(viewer),
                    "args": viewer_args,
                },
            }},
        }},
    }
    update_settings(settings, changes)

    task = {"label": TASK_NAME, "reveal": "no_focus", "hide": "on_success", "show_command": False, **task}
    tasks = [item for item in original_tasks if not isinstance(item, dict) or item.get("label") != TASK_NAME]
    tasks.append(task)
    keymap = deepcopy(original_keymap)
    binding = ["task::Spawn", {"task_name": TASK_NAME}]
    for item in keymap:
        if isinstance(item, dict) and item.get("context") == LATEX_EDITOR and isinstance(item.get("bindings"), dict):
            item["bindings"][shortcut] = binding
            break
    else:
        keymap.append({"context": LATEX_EDITOR, "bindings": {shortcut: binding}})

    save_json_when_changed(settings_path, original_settings, settings)
    save_json_when_changed(tasks_path, original_tasks, tasks)
    save_json_when_changed(keymap_path, original_keymap, keymap)


def configure_okular(zed):
    config = CONFIG / "okularpartrc"
    contents = config.read_text() if config.exists() else ""
    lines = contents.splitlines(keepends=True)
    section = "[Core General]"
    values = f"ExternalEditor=Custom\nExternalEditorCommand={shlex.quote(str(zed))} %f:%l\n"
    start = next((index for index, line in enumerate(lines) if line.strip() == section), None)
    if start is None:
        contents = contents.rstrip() + ("\n\n" if contents.strip() else "") + section + "\n" + values
    else:
        end = next((index for index in range(start + 1, len(lines))
                    if lines[index].lstrip().startswith("[")), len(lines))
        editor_keys = re.compile(r"^\s*ExternalEditor(?:Command)?(?:\[[^\]]*\])*\s*=")
        group = [line for line in lines[start + 1:end] if not editor_keys.match(line)]
        contents = "".join([section + "\n", values, *group, *lines[end:]])
    write_file(config, contents, mode=0o600, backup=True)


def configure_latexmk(rc=None):
    legacy = HOME_DIR / ".latexmkrc"
    rc = rc or CONFIG / "latexmk/latexmkrc"
    contents = rc.read_text() if rc.exists() else (legacy.read_text() if legacy.is_file() else "")
    begin, end = "# BEGIN LaTeX Workstation defaults", "# END LaTeX Workstation defaults"
    contents = re.sub(rf"(?ms)^{re.escape(begin)}\n.*?^{re.escape(end)}\n?", "", contents).lstrip("\n")
    defaults = f"{begin}\n$pdf_mode = 1;\nset_tex_cmds('-synctex=1 %O %S');\n{end}\n"
    # Let existing user and project compiler choices take precedence over the default.
    write_file(rc, defaults + ("\n" + contents if contents else ""), mode=0o600, backup=True)


def make_launcher(path, program, tex_bin):
    prefix = shlex.quote(f"{tex_bin}:{USER_BIN}")
    write_file(path, f'#!/bin/sh\nexport PATH={prefix}:"$PATH"\nexec {shlex.quote(str(program))} "$@"\n',
               mode=0o755)


def configure_fonts(tex_bin):
    content = command_output(tex_bin / "kpsewhich", "-var-value=TEXMFDIST", env=tex_environment(tex_bin))
    fonts = Path(content.strip()) / "fonts"
    paths = [fonts / child for child in ("opentype", "truetype") if (fonts / child).is_dir()]
    if not paths:
        return
    rules = "\n".join(f"  <dir>{escape(str(path))}</dir>" for path in paths)
    conf = CONFIG / "fontconfig/conf.d/09-latex-workstation.conf"
    changed = write_file(
        conf, '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">\n'
              f"<fontconfig>\n{rules}\n</fontconfig>\n",
        backup=True,
    )
    if changed:
        subprocess.run(["fc-cache", *paths], check=True)


def configure_path(tex_bin):
    prefix = f"{tex_bin}:{USER_BIN}"
    write_file(CONFIG / "environment.d/60-latex-workstation.conf", f"PATH={prefix}:${{PATH}}\n", backup=True)
    write_file(CONFIG / "latex-workstation/env.sh", f'export PATH={shlex.quote(prefix)}:"$PATH"\n', backup=True)


def verify_toolchain(latexmk, tex_bin, folder):
    # A fresh LuaTeX font cache makes the check independent of user caches.
    local_cache = folder / "texmf-var"
    local_cache.mkdir()
    env = {**tex_environment(tex_bin), "TEXMFVAR": str(local_cache)}
    for name in ("pdflatex", "xelatex", "lualatex", "bibtex", "biber"):
        tool = shutil.which(name, path=env["PATH"])
        if tool is None:
            raise RuntimeError(f"{name} is missing from the selected TeX installation.")
        print(command_output(tool, "--version", env=env).splitlines()[0], flush=True)
    minted = shutil.which("latexminted", path=env["PATH"])
    if minted is None or subprocess.run([minted, "--version"], env=env, capture_output=True).returncode:
        raise RuntimeError("latexminted could not run. Use a TeX Live 2026 repository with the current minted package.")

    project = folder / "SyncTeX smoke test"
    project.mkdir()
    source = project / "included.tex"
    source.write_text("This line is in an included source file.\n")
    main_tex = project / "main.tex"
    main_tex.write_text(
        r"""\documentclass{article}
\usepackage{minted}
\usepackage[backend=biber]{biblatex}
\addbibresource{refs.bib}
\begin{document}
Page one.
\newpage
\input{included}
\begin{minted}{python}
print("TeX Live")
\end{minted}
\cite{lamport}
\printbibliography
\end{document}
"""
    )
    (project / "refs.bib").write_text(
        "@book{lamport, author={Leslie Lamport}, title={LaTeX}, date={1994}}\n"
    )
    try:
        command_output(latexmk, "-pdf", "-synctex=1", "-halt-on-error", "-interaction=nonstopmode",
                       main_tex, env=env, cwd=project)
    except subprocess.CalledProcessError as error:
        raise RuntimeError("The smoke-test build failed:\n" + "\n".join(error.output.splitlines()[-35:])) from error
    synctex = shutil.which("synctex", path=env["PATH"])
    if synctex is None:
        raise RuntimeError("The selected TeX installation is missing synctex.")
    location = command_output(synctex, "view", "-i", f"1:1:{source}", "-o", project / "main.pdf", env=env)
    if not re.search(r"(?m)^Page:2$", location):
        raise RuntimeError("SyncTeX did not map the included source to the expected PDF page.")
    coordinates = dict(re.findall(r"(?m)^(Page|x|y):(.+)$", location))
    inverse_query = f"2:{coordinates['x']}:{coordinates['y']}:{project / 'main.pdf'}"
    inverse_result = command_output(synctex, "edit", "-o", inverse_query, env=env)
    if not re.search(r"(?m)^Line:1$", inverse_result) or not any(
            Path(line.removeprefix("Input:")).resolve() == source
            for line in inverse_result.splitlines() if line.startswith("Input:")):
        raise RuntimeError("The SyncTeX PDF position did not map back to the included source.")
    print("Build, Biber, minted and both SyncTeX lookups passed.", flush=True)

    engine_tex = project / "engines.tex"
    engine_tex.write_text(
        r"\documentclass{article}\begin{document}Test\end{document}" + "\n"
    )
    for option, output in (("-xelatex", "xe"), ("-lualatex", "lua")):
        try:
            command_output(latexmk, option, f"-outdir={output}", "-halt-on-error",
                           "-interaction=nonstopmode", engine_tex, env=env, cwd=project)
        except subprocess.CalledProcessError as error:
            raise RuntimeError(f"The {option[1:]} test failed:\n" +
                               "\n".join(error.output.splitlines()[-25:])) from error
        if not (project / output / "engines.pdf").is_file():
            raise RuntimeError(f"The {option[1:]} test produced no PDF.")
    print("XeLaTeX and LuaLaTeX builds passed.", flush=True)


def main():
    import fcntl

    if sys.version_info < (3, 9):
        raise RuntimeError("Python 3.9 or later is required.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-system-packages", action="store_true")
    parser.add_argument("--tex-repository", metavar="URL_OR_DIRECTORY")
    parser.add_argument("--configure-only", action="store_true")
    parser.add_argument("--editor", choices=("zed", "vscode"), help="Select Zed or VS Code.")
    args = parser.parse_args()
    if args.configure_only and args.tex_repository:
        parser.error("--tex-repository applies only to a full installation.")
    if os.name != "posix" or platform.system() != "Linux" or os.geteuid() == 0:
        raise RuntimeError("Run the installer as a regular Linux desktop user.")
    args.editor = choose_editor(args.editor)
    arch = platform.machine()
    if not args.configure_only:
        try:
            libc = os.confstr("CS_GNU_LIBC_VERSION")
        except (ValueError, OSError):
            libc = None
        if arch not in ("x86_64", "aarch64") or not libc:
            raise RuntimeError("The bundled download setup needs glibc Linux on x86_64 or aarch64. "
                               "Use --configure-only with native tools on other systems.")
        if tuple(map(int, libc.split()[-1].split("."))) < (2, 35):
            raise RuntimeError("The download setup requires glibc 2.35 or later. "
                               "Use --configure-only with native tools on older distributions.")
        system_dependencies(args.skip_system_packages, args.editor)

    STATE.mkdir(parents=True, exist_ok=True)
    with (STATE / "setup.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise RuntimeError("Another TeX Draftroom installation is running.") from error
        with tempfile.TemporaryDirectory(prefix="setup-", dir=STATE) as staging:
            install(args, arch, Path(staging))

    if BACKUPS.exists():
        print(f"Original configuration files: {BACKUPS}")
    if args.editor == "vscode":
        print_vscode_help()
    else:
        print("Ready in Zed: Ctrl+S to build, Ctrl+Alt+J to jump to the PDF.")
        print("In Okular Browse mode: Shift+left-click the PDF to jump to Zed.")


def install(args, arch, staging):
    if args.configure_only:
        latexmk = executable("latexmk")
        tex_bin = latexmk.parent
    else:
        tex_bin = install_tex(arch, args.tex_repository, staging)
        latexmk = tex_bin / "latexmk"
    configure_latexmk()
    # Use a separate build launcher so adding VS Code preserves an existing Zed setup.
    build = STATE / "bin" / ("latexmk-vscode" if args.editor == "vscode" else "latexmk")
    make_launcher(build, latexmk, tex_bin)
    verify_toolchain(build, tex_bin, staging)
    if args.editor == "vscode":
        code = install_vscode(arch, staging, args.configure_only)
        synctex = shutil.which("synctex", path=tex_environment(tex_bin)["PATH"])
        configure_vscode(code, build, synctex, args.configure_only)
    else:
        install_zed_workflow(args, arch, staging, build, tex_bin)
    if not args.configure_only:
        configure_fonts(tex_bin)
        configure_path(tex_bin)
        (STATE / "tex-install.pending").unlink(missing_ok=True)


def install_zed_workflow(args, arch, staging, build, tex_bin):
    if args.configure_only:
        zed, texlab = executable("zed"), executable("texlab")
    else:
        zed = install_zed(staging)
        texlab = install_texlab(arch, staging)
        install_extension(staging)
    okular = executable("okular")
    helper = STATE / "lib/latex-jump-to-pdf"
    jump = STATE / "bin/latex-jump-to-pdf"
    write_file(helper, (PACKAGE / "bin/latex-jump-to-pdf").read_bytes(), mode=0o755)
    make_launcher(jump, helper, tex_bin)
    configure_zed(
        build, texlab, okular,
        ["--unique", "--noraise", "file:%p#src:%l%f"],
        {"command": shlex.quote(str(jump))},
    )
    configure_okular(zed)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, tarfile.TarError, subprocess.CalledProcessError) as error:
        print(f"Setup failed: {error}", file=sys.stderr)
        sys.exit(1)
