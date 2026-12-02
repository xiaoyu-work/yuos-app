"""hardware-center — structured system-wide hardware inventory."""

import glob
import json
import os
import platform
import subprocess

from yuos_sdk import policy  # noqa: E402


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _read(path: str) -> str:
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read().strip()


def _cpu() -> dict:
    fields = json.loads(_run(["lscpu", "--json"]))["lscpu"]
    return {entry["field"].rstrip(":"): entry["data"] for entry in fields}


def _pci() -> list[str]:
    return _run(["lspci", "-nn", "-k"]).splitlines()


def _gpu() -> list[str]:
    return [
        line for line in _run(["lspci", "-nn"]).splitlines()
        if any(kind in line for kind in ("VGA compatible", "3D controller", "Display controller"))
    ]


def _memory() -> dict:
    info = {}
    for line in _read("/proc/meminfo").splitlines():
        key, _, value = line.partition(":")
        info[key] = value.strip()
    return info


def _storage() -> list[dict]:
    return json.loads(_run([
        "lsblk", "--json", "--bytes", "--nodeps", "--output",
        "PATH,TYPE,SIZE,MODEL,SERIAL,TRAN,ROTA,RM",
    ]))["blockdevices"]


def _drivers() -> list[dict]:
    modules = []
    for line in _read("/proc/modules").splitlines():
        name, size, used, *_ = line.split()
        modules.append({"module": name, "size": int(size), "used_by": int(used)})
    return modules


def _thermal() -> list[dict]:
    sensors = []
    for zone in sorted(glob.glob("/sys/class/thermal/thermal_zone*")):
        sensors.append({
            "zone": os.path.basename(zone),
            "type": _read(f"{zone}/type"),
            "celsius": int(_read(f"{zone}/temp")) / 1000,
        })
    return sensors


def _summary() -> dict:
    cpu = _cpu()
    return {
        "hostname": platform.node(),
        "kernel": platform.release(),
        "architecture": platform.machine(),
        "cpu": cpu.get("Model name"),
        "cpus": cpu.get("CPU(s)"),
        "memory_total": _memory().get("MemTotal"),
        "gpu": _gpu(),
    }


COMMANDS = {
    "summary": _summary,
    "cpu": _cpu,
    "gpu": _gpu,
    "pci": _pci,
    "usb": lambda: _run(["lsusb"]).splitlines(),
    "memory": _memory,
    "storage": _storage,
    "drivers": _drivers,
    "thermal": _thermal,
}


def inspect(command):
    policy.require("sys.observe", name="hardware")
    return {command: COMMANDS[command]()}