"""usb-guard — USB device authorization through USBGuard's D-Bus API."""

import glob
import json
import os
import re
import subprocess
import uuid

from yuos_sdk import policy  # noqa: E402
from yuos_sdk.app import data_dir  # noqa: E402


DEVICES = ("/org/usbguard1/Devices", "org.usbguard.Devices1")
POLICY = ("/org/usbguard1/Policy", "org.usbguard.Policy1")
LAST_RULE_ID = "4294967293"  # usbguard Rule::LastID: append at the end of the policy.
ENTRY_RE = re.compile(r"\((?:uint32 )?(\d+), '((?:[^'\\]|\\.)*)'\)")


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _usbguard(target: tuple[str, str], method: str, *arguments: str) -> str:
    path, interface = target
    return _run([
        "gdbus", "call", "--system", "--dest", "org.usbguard1", "--object-path", path,
        "--method", f"{interface}.{method}", *arguments,
    ])


def _entries(output: str) -> list[dict]:
    return [
        {"id": int(entry_id), "rule": re.sub(r"\\(.)", r"\1", rule)}
        for entry_id, rule in ENTRY_RE.findall(output)
    ]


def _rules() -> list[dict]:
    return _entries(_usbguard(POLICY, "listRules", "''"))


def _device_id(device: str) -> str:
    for entry in _entries(_usbguard(DEVICES, "listDevices", "match")):
        if f'via-port "{device}"' in entry["rule"]:
            return str(entry["id"])
    raise ValueError(f"no USB device is attached at port {device}")


def _backup() -> str:
    token = uuid.uuid4().hex
    (data_dir() / f"usb-guard-{token}.json").write_text(json.dumps(_rules()), encoding="utf-8")
    return token


def _require_confirmation(action: str, confirm: object) -> None:
    if confirm is not True:
        raise ValueError(f"{action} requires confirm=true")


def status() -> dict:
    policy.require("sys.observe", name="usb")
    return {
        "devices": _entries(_usbguard(DEVICES, "listDevices", "match")),
        "rules": _rules(),
    }


def authorize(device: str, state: str, confirm: bool = False) -> dict:
    if state == "off":
        _require_confirmation("deauthorization", confirm)
    policy.require("device.usb", name="control")
    target = "0" if state == "on" else "1"
    _usbguard(DEVICES, "applyDevicePolicy", _device_id(device), target, "false")
    return {"device": device, "state": state}


def block(device: str, confirm: bool) -> dict:
    _require_confirmation("block", confirm)
    policy.require("device.usb", name="control")
    token = _backup()
    output = _usbguard(DEVICES, "applyDevicePolicy", _device_id(device), "1", "true")
    rule_id = re.search(r"\d+", output.replace("uint32", "")).group()
    return {"device": device, "rule_id": rule_id, "backup_token": token}


def unblock(rule_id: str, confirm: bool) -> dict:
    _require_confirmation("unblock", confirm)
    policy.require("device.usb", name="control")
    token = _backup()
    _usbguard(POLICY, "removeRule", rule_id)
    return {"rule_id": rule_id, "removed": True, "backup_token": token}


def eject(device: str, confirm: bool) -> dict:
    _require_confirmation("eject", confirm)
    policy.require("device.usb", name="control")
    disks = sorted({
        os.path.basename(path)
        for path in glob.glob(f"/sys/bus/usb/devices/{device}/**/block/*", recursive=True)
    })
    if not disks:
        raise ValueError(f"no block device is attached at USB port {device}")
    for disk in disks:
        _run(["udisksctl", "power-off", "--block-device", f"/dev/{disk}"])
    return {"device": device, "powered_off": [f"/dev/{disk}" for disk in disks]}


def restore(backup_token: str, confirm: bool) -> dict:
    _require_confirmation("restore", confirm)
    policy.require("device.usb", name="control")
    saved = json.loads((data_dir() / f"usb-guard-{backup_token}.json").read_text(encoding="utf-8"))
    for entry in _rules():
        _usbguard(POLICY, "removeRule", str(entry["id"]))
    for entry in saved:
        _usbguard(POLICY, "appendRule", json.dumps(entry["rule"]), LAST_RULE_ID, "false")
    return {"backup_token": backup_token, "rules": len(saved)}