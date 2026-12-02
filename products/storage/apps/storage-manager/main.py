"""storage-manager — UDisks2 control and storage health diagnostics."""

import json
import os
import subprocess

from yuos_sdk import policy  # noqa: E402


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _udisks_object(device: str) -> str:
    name = os.path.basename(os.path.realpath(device))
    escaped = "".join(c if c.isalnum() else f"_{ord(c):02x}" for c in name)
    return f"/org/freedesktop/UDisks2/block_devices/{escaped}"


def status() -> dict:
    policy.require("sys.observe", name="storage")
    inventory = json.loads(_run([
        "lsblk", "--json", "--bytes", "--output",
        "PATH,NAME,TYPE,PKNAME,SIZE,RO,RM,HOTPLUG,TRAN,FSTYPE,LABEL,UUID,MOUNTPOINTS,MODEL,SERIAL,STATE",
    ]))
    return {"devices": inventory["blockdevices"]}


def health(device: str) -> dict:
    policy.require("sys.storage", name="diagnose")
    return {"device": device, "info": _run(["udisksctl", "info", "--block-device", device])}


def check(device: str) -> dict:
    policy.require("sys.storage", name="diagnose")
    output = _run([
        "gdbus", "call", "--system", "--dest", "org.freedesktop.UDisks2",
        "--object-path", _udisks_object(device),
        "--method", "org.freedesktop.UDisks2.Filesystem.Check", "{}",
    ])
    return {"device": device, "consistent": output.strip() == "(true,)"}


def mount(device: str) -> dict:
    policy.require("sys.mount", path=device)
    return {"device": device, "output": _run(["udisksctl", "mount", "--block-device", device]).strip()}


def unmount(device: str) -> dict:
    policy.require("sys.mount", path=device)
    return {"device": device, "output": _run(["udisksctl", "unmount", "--block-device", device]).strip()}


def eject(device: str) -> dict:
    policy.require("sys.mount", path=device)
    return {"device": device, "output": _run(["udisksctl", "power-off", "--block-device", device]).strip()}