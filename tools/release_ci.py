"""Provision declared release dependencies only on disposable GitHub Actions runners."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from release_common import ROOT
from release import load_plan

BASE = ["ca-certificates", "git", "gnupg", "gpgv", "dpkg-dev", "apt-utils", "xz-utils", "binutils"]
NATIVE = [
    "build-essential", "curl", "pkg-config", "cmake", "just",
    "libfontconfig-dev", "libfreetype-dev", "libwayland-dev", "libxkbcommon-dev",
    "libudev-dev", "libinput-dev", "libdbus-1-dev", "libsystemd-dev", "libegl-dev", "libgbm-dev",
]
EXTRA_NATIVE = {
    "editor": ["libglib2.0-dev"], "files": ["libglib2.0-dev"], "terminal": ["libglib2.0-dev", "nodejs", "npm"],
    "store": ["libflatpak-dev"],
    "wordcraft": ["libgtk-3-dev", "libx11-dev", "libxcursor-dev", "libxrandr-dev", "libxi-dev", "libasound2-dev"],
    "gridcraft": ["libgtk-3-dev", "libx11-dev", "libxcursor-dev", "libxrandr-dev", "libxi-dev", "libasound2-dev"],
    "deckcraft": ["libgtk-3-dev", "libx11-dev", "libxcursor-dev", "libxrandr-dev", "libxi-dev", "libasound2-dev"],
    "media-player": ["libgstreamer1.0-dev", "libgstreamer-plugins-base1.0-dev", "libglib2.0-dev"],
    "settings": ["libpipewire-0.3-dev", "libpulse-dev", "libxkbregistry-dev", "libclang-dev",
                 "gettext", "libglib2.0-dev", "libgstreamer1.0-dev",
                 "libgstreamer-plugins-base1.0-dev"],
    "workspace": ["ninja-build", "qt6-base-dev", "qt6-webchannel-dev", "qt6-webengine-dev", "libgl-dev", "libvulkan-dev"],
}


def dependencies(plan, mode, architecture, selection=None):
    result = list(BASE)
    if mode == "test":
        result.extend(["ripgrep", "bubblewrap", "dbus-daemon"])
    elif architecture != "all":
        result.extend(NATIVE)
        selected = [selection] if selection not in (None, "", "all") else plan["selections"]
        for item in selected:
            result.extend(EXTRA_NATIVE.get(item, []))
    return sorted(set(result))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["test", "build"])
    parser.add_argument("--plan", type=Path)
    parser.add_argument("--architecture", choices=["all", "amd64", "arm64"], default="all")
    parser.add_argument("--selection")
    options = parser.parse_args()
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise ValueError("CI provisioning is forbidden on a developer's host")
    scratch = ROOT / "build/ci-work"
    scratch.mkdir(parents=True, exist_ok=True)
    environment = {**os.environ, "TMPDIR": str(scratch), "DEBIAN_FRONTEND": "noninteractive"}
    plan = load_plan(options.plan) if options.plan else {"selections": []}
    sources = next((path for path in [
        Path("/etc/apt/sources.list.d/debian.sources"),
        Path("/etc/apt/sources.list.d/ubuntu.sources"),
    ] if path.is_file() and path.stat().st_size), None)
    if sources is None:
        raise ValueError("The runner has no declared Debian/Ubuntu distribution sources")
    sudo = [] if os.geteuid() == 0 else ["sudo"]
    apt = [*sudo, "apt-get", "-o", f"Dir::Etc::sourcelist={sources}", "-o", "Dir::Etc::sourceparts=-"]
    subprocess.run([*apt, "update", "-qq"], check=True, env=environment)
    subprocess.run([*apt, "install", "--no-install-recommends", "-y",
                    *dependencies(plan, options.mode, options.architecture, options.selection)],
                   check=True, env=environment)
    if options.mode == "test":
        subprocess.run([sys.executable, "-m", "pip", "install", "-r", "requirements-dev.txt"],
                       check=True, cwd=ROOT, env=environment)
        if set(plan["selections"]).intersection({"files", "capability:document-engine"}):
            subprocess.run([sys.executable, "-m", "pip", "install",
                            "pymupdf", "python-docx", "openpyxl", "python-pptx"], check=True, env=environment)
        # Every release suite uses nested bwrap fixtures, including runs without a selection plan.
        # This changes only the disposable runner, never an installed OS gate.
        setting = Path("/proc/sys/kernel/apparmor_restrict_unprivileged_userns")
        if setting.exists():
            subprocess.run([*sudo, "sysctl", "-w", "kernel.apparmor_restrict_unprivileged_userns=0"], check=True)


if __name__ == "__main__":
    main()
