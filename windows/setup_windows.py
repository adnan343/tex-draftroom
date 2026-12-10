#!/usr/bin/env python3
"""Configure TeX Draftroom after installing its Windows desktop apps."""

import argparse
import ctypes
import hashlib
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import setup as common


def default_tex_root():
    return common.DATA / "texlive" / common.YEAR


def tex_root_from_args(directory):
    if directory is None:
        return default_tex_root()
    return directory.expanduser().resolve()


def full_tex_live(root):
    database = root / "tlpkg/texlive.tlpdb"
    engine = root / "bin/windows/pdflatex.exe"
    if not database.is_file() or not engine.is_file():
        return False
    return (
        re.search(r"(?m)^name scheme-full$", database.read_text(encoding="utf-8", errors="replace"))
        and f"TeX Live {common.YEAR}" in common.command_output(engine, "--version")
    )


def extract_installer(archive, destination):
    with zipfile.ZipFile(archive) as payload:
        for entry in payload.infolist():
            path = PurePosixPath(entry.filename)
            if (path.is_absolute() or ".." in path.parts or "\\" in entry.filename
                    or ":" in entry.filename or stat.S_ISLNK(entry.external_attr >> 16)):
                raise RuntimeError(f"Unexpected path in the TeX Live installer: {entry.filename}")
        payload.extractall(destination)


def check_release(installer):
    metadata = installer.parent / "release-texlive.txt"
    return metadata.is_file() and re.search(rf"\bversion {common.YEAR}\b", metadata.read_text())


def find_installer(repo, staging):
    if repo and not repo.startswith("https://"):
        local = Path(repo).expanduser().resolve()
        installer = local / "install-tl"
        if installer.is_file() and check_release(installer):
            return installer, local.as_posix()
        raise RuntimeError(f"Choose a local TeX Live {common.YEAR} installer with its package archives.")

    live = repo or common.CTAN
    candidates = [(live, live)]
    if not repo:
        candidates.append((f"{common.HISTORIC}/tlnet-final", common.HISTORIC))
    for index, (mirror, source) in enumerate(candidates):
        archive = staging / "install-tl.zip"
        checksum = staging / "install-tl.zip.sha512"
        try:
            common.fetch(f"{source.rstrip('/')}/install-tl.zip", archive)
            common.fetch(f"{source.rstrip('/')}/install-tl.zip.sha512", checksum)
        except subprocess.CalledProcessError:
            if repo:
                raise
            continue
        fields = checksum.read_text(encoding="ascii").split()
        if not fields or hashlib.sha512(archive.read_bytes()).hexdigest() != fields[0].lower():
            raise RuntimeError("The TeX Live installer failed the published SHA-512 check.")
        target = staging / f"tex-installer-{index}"
        extract_installer(archive, target)
        installers = list(target.glob("install-tl-*/install-tl"))
        if len(installers) == 1 and check_release(installers[0]):
            return installers[0], mirror
    raise RuntimeError(f"Could not locate the TeX Live {common.YEAR} installer. Set -TexRepository to a working mirror.")


def install_tex(root, repo, staging):
    tex_bin = root / "bin/windows"
    pending = common.STATE / "tex-install.pending"
    if pending.exists() and Path(pending.read_text().strip()) != root:
        raise RuntimeError(f"An unfinished install is recorded in {pending}.")
    if full_tex_live(root):
        print(f"Using full TeX Live {common.YEAR} in {root}.", flush=True)
        return tex_bin
    if root.exists() and not pending.is_file():
        raise RuntimeError(f"{root} already exists. Use -ConfigureOnly with a working installation or select another -TexDirectory.")
    if shutil.disk_usage(root.parent).free < 6 * 1024**3:
        raise RuntimeError(f"Allow at least 6 GiB of free space in {root.parent}.")

    installer, mirror = find_installer(repo, staging)
    perl_home = installer.parent / "tlpkg/tlperl"
    perl = perl_home / "bin/perl.exe"
    if not perl.is_file():
        raise RuntimeError("The Windows TeX Live installer requires its bundled Perl executable.")
    profile = staging / "texlive.profile"
    profile.write_text(
        f"selected_scheme scheme-full\nTEXDIR {root.as_posix()}\n"
        f"TEXMFLOCAL {(root.parent / 'texmf-local').as_posix()}\n"
        "binary_windows 1\ninstopt_adjustpath 0\ninstopt_adjustrepo 0\n"
        "tlpdbopt_w32_multi_user 0\ntlpdbopt_desktop_integration 0\ntlpdbopt_file_assocs 0\n"
        "tlpdbopt_install_docfiles 0\ntlpdbopt_install_srcfiles 0\n",
        encoding="ascii",
    )
    pending.write_text(str(root) + "\n", encoding="utf-8")
    log = common.STATE / "texlive-install.log"
    print(f"Installing full TeX Live {common.YEAR}. Detailed log: {log}", flush=True)
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith("PERL")}
    env["PATH"] = os.pathsep.join([str(perl_home / "bin"), env.get("PATH", "")])
    env["PERL5LIB"] = str(perl_home / "lib")
    env["TEXLIVE_PREFETCH"] = env.get("TEXLIVE_PREFETCH", "16")
    installer_log = staging / "texlive-install.log"
    try:
        subprocess.run(
            [perl, installer, "--profile", profile, "--repository", mirror, "--logfile", installer_log],
            check=True, env=env, cwd=staging,
        )
    finally:
        if installer_log.is_file():
            shutil.copyfile(installer_log, log)
    if not full_tex_live(root):
        raise RuntimeError(f"TeX Live installation did not complete. See {log}.")
    return tex_bin


def existing_tex_bin(directory):
    candidates = [tex_root_from_args(directory) / "bin/windows"]
    if directory is None:
        candidates.append(Path(os.environ.get("SystemDrive", "C:") + "\\") / "texlive" / common.YEAR / "bin/windows")
        tool = shutil.which("latexmk.exe")
        if tool:
            candidates.append(Path(tool).parent)
    for path in candidates:
        if (path / "latexmk.exe").is_file() and (path / "synctex.exe").is_file():
            return path
    raise RuntimeError("Could not find TeX Live. Pass -TexDirectory with the root of your existing installation.")


def with_path(path, directories):
    def normalized(value):
        return os.path.normcase(os.path.normpath(os.path.expandvars(value.strip('"'))))

    added = {normalized(str(directory)) for directory in directories}
    previous = [part for part in path.split(os.pathsep) if part and normalized(part) not in added]
    return os.pathsep.join([*(str(directory) for directory in directories), *previous])


def update_user_path(directories):
    import winreg

    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, "Environment", 0,
                            winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE) as key:
        try:
            previous, value_type = winreg.QueryValueEx(key, "Path")
        except FileNotFoundError:
            previous, value_type = "", winreg.REG_EXPAND_SZ
        if value_type not in (winreg.REG_SZ, winreg.REG_EXPAND_SZ):
            raise RuntimeError("The current user's Path registry value has an unexpected format.")
        updated = with_path(previous, directories)
        if updated == previous:
            return
        winreg.SetValueEx(key, "Path", 0, value_type, updated)

    notify = ctypes.windll.user32.SendMessageTimeoutW
    notify.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_wchar_p,
                       ctypes.c_uint, ctypes.c_uint, ctypes.POINTER(ctypes.c_size_t)]
    result = ctypes.c_size_t()
    notify(0xFFFF, 0x001A, 0, "Environment", 0x0002, 3000, ctypes.byref(result))


def configure_sumatra(zed, viewer):
    # A portable copy with its own settings keeps them beside the executable.
    adjacent = viewer.with_name("SumatraPDF-settings.txt")
    path = adjacent if adjacent.is_file() else common.DATA / "SumatraPDF/SumatraPDF-settings.txt"
    previous = path.read_text(encoding="utf-8-sig") if path.exists() else ""
    values = {
        "EnableTeXEnhancements": "true",
        "ReuseInstance": "true",
        "ReloadModifiedDocuments": "true",
        "InverseSearchCmdLine": f'"{zed}" "%f:%l"',
    }
    lines = previous.splitlines(keepends=True)
    for option in values:
        pattern = re.compile(rf"^{option}[ \t]*=")
        lines = [line for line in lines if not pattern.match(line)]
    settings = "".join(f"{option} = {value}\n" for option, value in values.items())
    common.write_file(path, settings + "".join(lines), backup=True)


def latexmk_user_config():
    home = Path(os.environ.get("HOME") or common.HOME_DIR)
    xdg = Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config")
    existing = xdg / "latexmk/latexmkrc"
    return existing if existing.is_file() else home / ".latexmkrc"


def configure_workflow(tex_bin, texlab, zed, viewer):
    helper = common.STATE / "lib/latex_jump_to_pdf.py"
    common.write_file(helper, (common.PACKAGE / "bin/latex-jump-to-pdf").read_bytes())
    common.configure_zed(
        tex_bin / "latexmk.exe", texlab, viewer,
        ["-reuse-instance", "-forward-search", "%f", "%l", "%p"],
        {
            "command": "python.exe",
            "args": ["-P", "-m", "latex_jump_to_pdf"],
            "env": {
                "PATH": os.environ["PATH"],
                "PYTHONPATH": str(helper.parent),
                "LATEX_WORKSTATION_VIEWER": str(viewer),
                "LATEX_WORKSTATION_SYNCTEX": str(tex_bin / "synctex.exe"),
            },
        },
    )
    configure_sumatra(zed, viewer)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", choices=("zed", "vscode"), default="zed")
    parser.add_argument("--editor-cli", "--zed", type=Path, required=True)
    parser.add_argument("--viewer", type=Path)
    parser.add_argument("--configure-only", action="store_true")
    parser.add_argument("--tex-directory", type=Path)
    parser.add_argument("--tex-repository")
    args = parser.parse_args()
    if os.name != "nt" or sys.version_info < (3, 11):
        parser.error("Run this installer with Python 3.11 or later on Windows.")
    if args.configure_only and args.tex_repository:
        parser.error("--tex-repository applies only to a full installation.")
    if not args.editor_cli.is_file():
        parser.error("Use the full path to the selected editor CLI.")
    if args.editor == "zed" and (args.viewer is None or not args.viewer.is_file()):
        parser.error("Use the full path to SumatraPDF for Zed.")

    root = tex_root_from_args(args.tex_directory)
    if not args.configure_only and not str(root).isascii():
        parser.error("TeX Live needs a writable ASCII installation path. Set -TexDirectory to such a path.")
    staging_parent = None
    if not args.configure_only:
        staging_parent = root.parent
        staging_parent.mkdir(parents=True, exist_ok=True)
    common.STATE.mkdir(parents=True, exist_ok=True)
    import msvcrt
    with (common.STATE / "setup.lock").open("a+b") as lock:
        try:
            lock.seek(0)
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError as error:
            raise RuntimeError("Another TeX Draftroom installation is running.") from error

        with tempfile.TemporaryDirectory(prefix="latex-setup-", dir=staging_parent) as workspace:
            staging = Path(workspace)
            if args.configure_only:
                tex_bin = existing_tex_bin(args.tex_directory)
            else:
                tex_bin = install_tex(root, args.tex_repository, staging)
            python_bin = Path(sys.executable).parent
            os.environ["PATH"] = with_path(os.environ.get("PATH", ""), (tex_bin, python_bin))
            common.configure_latexmk(latexmk_user_config())
            common.verify_toolchain(tex_bin / "latexmk.exe", tex_bin, staging)
            if args.editor == "vscode":
                common.configure_vscode(
                    args.editor_cli, tex_bin / "latexmk.exe", tex_bin / "synctex.exe", args.configure_only,
                    tool_env={"PATH": os.environ["PATH"]},
                )
            else:
                texlab = common.install_texlab("x86_64", staging, windows=True, configure_only=args.configure_only)
                if not args.configure_only:
                    common.install_extension(staging)
                configure_workflow(tex_bin, texlab, args.editor_cli, args.viewer)
            if not args.configure_only:
                update_user_path((tex_bin, python_bin, args.editor_cli.parent))
                (common.STATE / "tex-install.pending").unlink(missing_ok=True)

    if common.BACKUPS.exists():
        print(f"Original configuration files: {common.BACKUPS}")
    if args.editor == "vscode":
        common.print_vscode_help()
    else:
        print("Ready in Zed: Ctrl+S to build, Ctrl+Alt+J to jump to the PDF.")
        print("In SumatraPDF, double-click rendered text to jump back to Zed.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        print(f"Setup failed: {error}", file=sys.stderr)
        sys.exit(1)
