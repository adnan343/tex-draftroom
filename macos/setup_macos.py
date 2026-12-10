#!/usr/bin/env python3
"""Install and configure the Zed and Skim LaTeX workflow on macOS."""

import argparse
import hashlib
import os
import plistlib
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import setup as common

SKIM_ID = "net.sourceforge.skim-app.skim"
ZED_ID = "dev.zed.Zed"
ZED_CLI = "Contents/MacOS/cli"
DISPLAYLINE = "Contents/SharedSupport/displayline"
ZED_RELEASE = "https://github.com/zed-industries/zed/releases/download/v1.31.0"
ZED_CHECKSUMS = {
    "aarch64": "bc101faab896a34f4f10f09ccb39edbbccc06aa4ba8b220703b6173d7284abf0",
    "x86_64": "98abce659bd96daaa19ede1861fb99db3e6bf6c21dcb7987558375310e846350",
}
SKIM_DMG = "https://downloads.sourceforge.net/skim-app/Skim/Skim-1.7.20/Skim-1.7.20.dmg"
SKIM_SHA256 = "52f38dd90f975dfa20c77f7e09f6deb9a85db02d8271cd7c792ccd376ad3da4b"
MACTEX_PKG = "mactex-20260324.pkg"
MACTEX_SHA512 = (
    "68a62ac1d9e94bc049a64997bb60bd5969b5a82f5e16ad18cb776947e9f109c74be"
    "56ec9abbd2569b3abd1373929fe39586a7bb8c2179a72d9b914a513055623"
)
MACTEX_BIN = Path("/usr/local/texlive/2026/bin/universal-darwin")
DEFAULT_TEX_BIN = Path("/Library/TeX/texbin")


def download(url, target, checksum, algorithm="sha256"):
    print(f"Downloading {target.name} from its upstream publisher.", flush=True)
    subprocess.run([
        "/usr/bin/curl", "--fail", "--location", "--retry", "2", "--connect-timeout", "15",
        "--proto", "=https", "--proto-redir", "=https", "--output", target, url,
    ], check=True)
    with target.open("rb") as payload:
        digest = hashlib.file_digest(payload, algorithm).hexdigest()
    if digest != checksum:
        raise RuntimeError(f"{target.name} failed its published {algorithm.upper()} check.")


def app_tool(app, bundle_id, relative_tool):
    plist = app / "Contents/Info.plist"
    tool = app / relative_tool
    if plist.is_file() and os.access(tool, os.X_OK):
        with plist.open("rb") as source:
            if plistlib.load(source).get("CFBundleIdentifier") == bundle_id:
                return tool
    return None


def ensure_app(name, bundle_id, relative_tool, url, checksum, staging, configure_only):
    personal_apps = common.HOME_DIR / "Applications"
    target = personal_apps / f"{name}.app"
    for candidate in (target, Path("/Applications") / target.name):
        if tool := app_tool(candidate, bundle_id, relative_tool):
            return tool
    if configure_only or target.exists() or target.is_symlink():
        raise RuntimeError(f"Install a working {name}.app in /Applications or ~/Applications.")

    image = staging / f"{name}.dmg"
    download(url, image, checksum)
    personal_apps.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="mount-", dir=staging) as mount:
        subprocess.run(["/usr/bin/hdiutil", "attach", "-nobrowse", "-readonly",
                        "-mountpoint", mount, image], check=True)
        try:
            app = Path(mount) / target.name
            if not app_tool(app, bundle_id, relative_tool):
                raise RuntimeError(f"The disk image does not contain the expected {name}.app.")
            subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", app], check=True)
            with tempfile.TemporaryDirectory(prefix=".latex-workstation-", dir=personal_apps) as temporary:
                copy = Path(temporary) / target.name
                subprocess.run(["/usr/bin/ditto", app, copy], check=True)
                copy.rename(target)
        finally:
            subprocess.run(["/usr/bin/hdiutil", "detach", mount], check=True)
    image.unlink()
    return target / relative_tool


def full_tex_live(tex_bin):
    if not (tex_bin / "latexmk").is_file() or not (tex_bin / "tlmgr").is_file():
        return False
    try:
        version = common.command_output(tex_bin / "tlmgr", "--version")
        scheme = common.command_output(tex_bin / "tlmgr", "info", "--only-installed", "scheme-full")
    except (OSError, subprocess.CalledProcessError):
        return False
    return (f"TeX Live (https://tug.org/texlive) version {common.YEAR}" in version
            and re.search(r"(?m)^installed:\s+Yes$", scheme) is not None)


def ensure_tex(staging, configure_only):
    if configure_only:
        latexmk = shutil.which("latexmk")
        return Path(latexmk).absolute().parent if latexmk else DEFAULT_TEX_BIN
    for tex_bin in (MACTEX_BIN, DEFAULT_TEX_BIN):
        if full_tex_live(tex_bin):
            return tex_bin
    if shutil.disk_usage(staging).free < 16 * 1024**3:
        raise RuntimeError("Full MacTeX installation needs at least 16 GiB of free space for setup.")

    pkg = staging / MACTEX_PKG
    download(f"https://tug.ctan.org/systems/mac/mactex/{MACTEX_PKG}", pkg, MACTEX_SHA512, "sha512")
    subprocess.run(["/usr/sbin/spctl", "--assess", "--type", "install", "--verbose", pkg], check=True)
    print("Installing full MacTeX 2026. macOS may ask for your admin password.", flush=True)
    subprocess.run(["/usr/bin/sudo", "/usr/sbin/installer", "-pkg", pkg, "-target", "/"], check=True)
    pkg.unlink()
    if not full_tex_live(MACTEX_BIN):
        raise RuntimeError(f"The full MacTeX toolchain was not found at {MACTEX_BIN}.")
    return MACTEX_BIN


def configure_skim(zed):
    preferences = {
        "SKTeXEditorPreset": "",
        "SKTeXEditorCommand": str(zed),
        "SKTeXEditorArguments": '"%file":%line',
        "SKAutoCheckFileUpdate": False,
    }
    defaults = ["/usr/bin/defaults"]
    previous = subprocess.run([*defaults, "export", SKIM_ID, "-"], capture_output=True)
    original = plistlib.loads(previous.stdout) if previous.returncode == 0 else {}
    if all(original.get(key) == value for key, value in preferences.items()):
        return
    if original:
        common.write_file(common.BACKUPS / "Skim.plist", previous.stdout, mode=0o600)
    for key, value in preferences.items():
        value_args = ["-bool", "false"] if value is False else ["-string", value]
        subprocess.run([*defaults, "write", SKIM_ID, key, *value_args], check=True)


def configure(tex_bin, texlab, zed, displayline, staging):
    for tool in ("latexmk", "synctex"):
        if not os.access(tex_bin / tool, os.X_OK):
            raise RuntimeError(f"{tool} was not found in {tex_bin}. Put an existing TeX installation on PATH.")
    bin_dir = common.STATE / "bin"
    helper = common.STATE / "lib/latex-jump-to-pdf"
    latexmk = bin_dir / "latexmk"
    jump = bin_dir / "latex-jump-to-pdf"
    python_shim = bin_dir / "python3"
    python = shlex.quote(sys.executable)
    common.write_file(python_shim, f'#!/bin/sh\nexec {python} "$@"\n', mode=0o755)
    common.write_file(helper, (common.PACKAGE / "bin/latex-jump-to-pdf").read_bytes())
    path_prefix = shlex.quote(os.pathsep.join((str(bin_dir), str(tex_bin), "/usr/local/bin", "/opt/homebrew/bin")))
    path_line = f'export PATH={path_prefix}:"$PATH"\n'
    common.write_file(
        latexmk, f'#!/bin/sh\n{path_line}exec {shlex.quote(str(tex_bin / "latexmk"))} "$@"\n', mode=0o755,
    )
    common.write_file(
        jump, f'#!/bin/sh\n{path_line}'
        f'export LATEX_WORKSTATION_VIEWER={shlex.quote(str(displayline))}\n'
        f'export LATEX_WORKSTATION_SYNCTEX={shlex.quote(str(tex_bin / "synctex"))}\n'
        f'exec {python} {shlex.quote(str(helper))} "$@"\n', mode=0o755,
    )
    # latexmk reads the XDG user file first when present, then falls back to ~/.latexmkrc.
    xdg_rc = Path(os.environ.get("XDG_CONFIG_HOME") or common.CONFIG) / "latexmk/latexmkrc"
    common.configure_latexmk(xdg_rc if xdg_rc.is_file() else common.HOME_DIR / ".latexmkrc")

    os.environ["PATH"] = os.pathsep.join((str(bin_dir), os.environ["PATH"]))
    common.verify_toolchain(latexmk, tex_bin, staging)
    common.configure_zed(
        latexmk, texlab, displayline, ["-r", "-g", "%l", "%p", "%f"],
        {"command": shlex.quote(str(jump))}, shortcut="cmd-alt-j",
    )
    configure_skim(zed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--configure-only", action="store_true", help="Use the installed native tools.")
    args = parser.parse_args()
    if sys.platform != "darwin" or os.geteuid() == 0:
        parser.error("Run install-macos.sh on macOS as your regular desktop user.")
    # Select native apps even if Terminal itself was launched with Rosetta.
    arm = subprocess.run(["/usr/sbin/sysctl", "-n", "hw.optional.arm64"], capture_output=True, text=True)
    arch = "aarch64" if arm.stdout.strip() == "1" else "x86_64"
    if subprocess.run(["/usr/bin/pgrep", "-x", "zed|Zed|Skim"], stdout=subprocess.DEVNULL).returncode == 0:
        raise RuntimeError("Quit Zed and Skim before running setup so they reload the new settings.")

    with tempfile.TemporaryDirectory(prefix="latex-workstation-") as temporary:
        staging = Path(temporary).resolve()
        tex_bin = ensure_tex(staging, args.configure_only)
        zed = ensure_app("Zed", ZED_ID, ZED_CLI, f"{ZED_RELEASE}/Zed-{arch}.dmg",
                         ZED_CHECKSUMS[arch], staging, args.configure_only)
        displayline = ensure_app("Skim", SKIM_ID, DISPLAYLINE, SKIM_DMG,
                                 SKIM_SHA256, staging, args.configure_only)
        texlab = common.install_texlab(arch, staging, macos=True, configure_only=args.configure_only)
        if not args.configure_only:
            common.install_extension(staging)
        configure(tex_bin, texlab, zed, displayline, staging)

    if common.BACKUPS.exists():
        print(f"Original configuration files: {common.BACKUPS}")
    print("Ready in Zed: Command+S to build and Command+Option+J to jump to the PDF.")
    print("In Skim, Shift+Command-click the PDF to jump back to Zed.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, tarfile.TarError, subprocess.CalledProcessError) as error:
        print(f"macOS setup failed: {error}", file=sys.stderr)
        sys.exit(1)
