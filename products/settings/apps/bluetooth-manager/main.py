"""bluetooth-manager — BlueZ control over the system D-Bus."""

import json
import subprocess
import time



def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _call(path: str, interface: str, method: str, *args: str) -> None:
    _run("busctl", "--timeout=120", "call", "org.bluez", path, interface, method, *args)


def _set(path: str, interface: str, name: str, value: bool) -> None:
    _run("busctl", "set-property", "org.bluez", path, interface, name, "b", str(value).lower())


def _inventory(interface: str) -> list[dict]:
    reply = json.loads(
        _run(
            "busctl", "--json=short", "call", "org.bluez", "/",
            "org.freedesktop.DBus.ObjectManager", "GetManagedObjects",
        )
    )
    return [
        {
            "path": path,
            **{key.lower(): value["data"] for key, value in interfaces[interface].items()},
        }
        for path, interfaces in reply["data"][0].items()
        if interface in interfaces
    ]


def _adapter_path(adapter: str) -> str:
    for item in _inventory("org.bluez.Adapter1"):
        if item["address"].upper() == adapter.upper():
            return item["path"]
    raise RuntimeError(f"Bluetooth adapter {adapter} not found")


def _device_path(adapter: str, device: str) -> str:
    return f"{_adapter_path(adapter)}/dev_{device.upper().replace(':', '_')}"


def status() -> dict:
    pass
    return {
        "adapters": _inventory("org.bluez.Adapter1"),
        "devices": _inventory("org.bluez.Device1"),
    }


def power(adapter: str, state: str) -> dict:
    pass
    _set(_adapter_path(adapter), "org.bluez.Adapter1", "Powered", state == "on")
    return {"adapter": adapter, "powered": state == "on"}


def scan(adapter: str, seconds: int = 10) -> dict:
    pass
    path = _adapter_path(adapter)
    # A discovery session lives as long as its D-Bus client, so keep one
    # bluetoothctl process open for the whole scan window.
    process = subprocess.Popen(
        ["bluetoothctl"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    process.stdin.write(f"select {adapter}\nscan on\n")
    process.stdin.flush()
    time.sleep(seconds)
    output, _ = process.communicate("scan off\nquit\n")
    failures = [line.strip() for line in output.splitlines() if "Failed" in line]
    if failures:
        raise RuntimeError("\n".join(failures))
    return {
        "adapter": adapter,
        "devices": [
            device
            for device in _inventory("org.bluez.Device1")
            if device["adapter"] == path
        ],
    }


def pair(adapter: str, device: str) -> dict:
    pass
    # BlueZ asks the session's default agent for any PIN/passkey; without one
    # it falls back to NoInputNoOutput ("just works") pairing.
    _call(_device_path(adapter, device), "org.bluez.Device1", "Pair")
    return {"adapter": adapter, "device": device, "paired": True}


def _no_pairing_session() -> dict:
    raise RuntimeError(
        "bluetooth-manager.pair completes pairing directly through BlueZ; "
        "there is no separate pairing session"
    )


def pair_status(pairing_id: str) -> dict:
    return _no_pairing_session()


def pair_respond(pairing_id: str, response: str) -> dict:
    return _no_pairing_session()


def pair_cancel(pairing_id: str) -> dict:
    return _no_pairing_session()


def connect(adapter: str, device: str) -> dict:
    pass
    _call(_device_path(adapter, device), "org.bluez.Device1", "Connect")
    return {"adapter": adapter, "device": device, "connected": True}


def disconnect(adapter: str, device: str) -> dict:
    pass
    _call(_device_path(adapter, device), "org.bluez.Device1", "Disconnect")
    return {"adapter": adapter, "device": device, "connected": False}


def trust(adapter: str, device: str) -> dict:
    pass
    _set(_device_path(adapter, device), "org.bluez.Device1", "Trusted", True)
    return {"adapter": adapter, "device": device, "trusted": True}


def untrust(adapter: str, device: str) -> dict:
    pass
    _set(_device_path(adapter, device), "org.bluez.Device1", "Trusted", False)
    return {"adapter": adapter, "device": device, "trusted": False}


def forget(adapter: str, device: str) -> dict:
    pass
    path = _adapter_path(adapter)
    device_path = f"{path}/dev_{device.upper().replace(':', '_')}"
    _call(path, "org.bluez.Adapter1", "RemoveDevice", "o", device_path)
    return {"adapter": adapter, "device": device, "forgotten": True}


def widget_devices() -> dict:
    current = status()
    adapter = current["adapters"][0] if current["adapters"] else None
    devices = sorted(
        (device for device in current["devices"] if device.get("paired")),
        key=lambda device: not device.get("connected"),
    )
    items = [
        {
            "title": (device.get("alias") or device.get("name") or device["address"])[:120],
            "detail": "Connected" if device.get("connected") else "Not connected",
        }
        for device in devices[:12]
    ]
    snapshot = {
        "title": "Bluetooth",
        "detail": ("On" if adapter["powered"] else "Off") if adapter else "No adapter",
        "items": items,
        "refresh_seconds": 60,
    }
    if adapter:
        snapshot["actions"] = [{
            "id": "power",
            "arguments": {"adapter": adapter["address"], "state": "off" if adapter["powered"] else "on"},
        }]
    return snapshot
