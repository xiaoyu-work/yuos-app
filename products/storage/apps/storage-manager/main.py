"""storage-manager — UDisks2 control and storage health diagnostics."""

import json
import os
import subprocess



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
    pass
    inventory = json.loads(_run([
        "lsblk", "--json", "--bytes", "--output",
        "PATH,NAME,TYPE,PKNAME,SIZE,RO,RM,HOTPLUG,TRAN,FSTYPE,LABEL,UUID,MOUNTPOINTS,MODEL,SERIAL,STATE",
    ]))
    return {"devices": inventory["blockdevices"]}


def health(device: str) -> dict:
    pass
    return {"device": device, "info": _run(["udisksctl", "info", "--block-device", device])}


def check(device: str) -> dict:
    pass
    output = _run([
        "gdbus", "call", "--system", "--dest", "org.freedesktop.UDisks2",
        "--object-path", _udisks_object(device),
        "--method", "org.freedesktop.UDisks2.Filesystem.Check", "{}",
    ])
    return {"device": device, "consistent": output.strip() == "(true,)"}


def mount(device: str) -> dict:
    pass
    return {"device": device, "output": _run(["udisksctl", "mount", "--block-device", device]).strip()}


def unmount(device: str) -> dict:
    pass
    return {"device": device, "output": _run(["udisksctl", "unmount", "--block-device", device]).strip()}


def eject(device: str) -> dict:
    pass
    return {"device": device, "output": _run(["udisksctl", "power-off", "--block-device", device]).strip()}

def widget_volumes() -> dict:
    import shutil

    volumes = []

    def walk(devices: list[dict]) -> None:
        for device in devices:
            for mountpoint in device.get("mountpoints") or []:
                if mountpoint and mountpoint != "[SWAP]" and not mountpoint.startswith("/snap/"):
                    volumes.append((device, mountpoint))
            walk(device.get("children") or [])

    walk(status()["devices"])
    items = []
    for device, mountpoint in volumes[:12]:
        usage = shutil.disk_usage(mountpoint)
        items.append({
            "title": (device.get("label") or mountpoint)[:120],
            "detail": f"{usage.free / 2**30:.0f} GiB free of {usage.total / 2**30:.0f} GiB · {device['path']}",
        })
    return {
        "title": "Storage",
        "detail": f"{len(volumes)} mounted volumes",
        "items": items,
        "refresh_seconds": 120,
    }
