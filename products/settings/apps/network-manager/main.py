"""network-manager — NetworkManager control through nmcli."""

import subprocess

from yuos_sdk import policy
from yuos_sdk.credentials import load_credential


CONNECTION_FIELDS = "NAME,UUID,TYPE,DEVICE,ACTIVE,STATE"


def _nmcli(*args: str) -> str:
    result = subprocess.run(
        ["nmcli", *args], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _split(line: str) -> list[str]:
    # nmcli --terse escapes ':' and '\' inside values with a backslash.
    fields, current, escaped = [], "", False
    for character in line:
        if escaped:
            current += character
            escaped = False
        elif character == "\\":
            escaped = True
        elif character == ":":
            fields.append(current)
            current = ""
        else:
            current += character
    fields.append(current)
    return fields


def _rows(fields: str, *args: str) -> list[dict]:
    keys = [key.lower().replace("-", "_") for key in fields.split(",")]
    output = _nmcli("--terse", "--fields", fields, *args)
    return [dict(zip(keys, _split(line))) for line in output.splitlines() if line]


def status() -> dict:
    policy.require("sys.observe", name="network")
    general = _rows("STATE,CONNECTIVITY,NETWORKING,WIFI-HW,WIFI,WWAN-HW,WWAN", "general")
    return {
        **general[0],
        "devices": _rows("DEVICE,TYPE,STATE,CONNECTION", "device"),
    }


def list_wifi() -> dict:
    policy.require("sys.observe", name="network")
    fields = "IN-USE,SSID,BSSID,SIGNAL,SECURITY,CHAN,DEVICE"
    return {"networks": _rows(fields, "device", "wifi", "list")}


def list_connections() -> dict:
    policy.require("sys.observe", name="network")
    return {"connections": _rows(CONNECTION_FIELDS, "connection", "show")}


def list_vpns() -> dict:
    policy.require("sys.observe", name="network")
    connections = _rows(CONNECTION_FIELDS, "connection", "show")
    return {
        "profiles": [
            connection
            for connection in connections
            if connection["type"] in {"vpn", "wireguard"}
        ]
    }


def connect_wifi(ssid: str, credential: str | None = None) -> dict:
    policy.require("net.manage", name="wifi")
    args = ["device", "wifi", "connect", ssid]
    if credential is not None:
        policy.require("secret.read", name=credential)
        namespace, _, name = credential.rpartition("/")
        password, error = load_credential(name, namespace=namespace or "default")
        if error:
            raise RuntimeError(error)
        args.extend(["password", password])
    return {"ssid": ssid, "result": _nmcli(*args).strip()}


def disconnect_wifi(device: str) -> dict:
    policy.require("net.manage", name="wifi")
    return {"device": device, "result": _nmcli("device", "disconnect", device).strip()}


def forget_wifi(connection: str) -> dict:
    policy.require("net.manage", name="wifi")
    return {
        "connection": connection,
        "result": _nmcli("connection", "delete", connection).strip(),
    }


def set_wifi(state: str) -> dict:
    policy.require("net.manage", name="wifi")
    _nmcli("radio", "wifi", state)
    return {"wifi": state}


def set_airplane_mode(state: str) -> dict:
    policy.require("net.manage", name="airplane")
    _nmcli("radio", "all", "off" if state == "on" else "on")
    return {"airplane": state}


def activate_vpn(profile: str) -> dict:
    policy.require("net.manage", name="vpn")
    return {"profile": profile, "result": _nmcli("connection", "up", profile).strip()}


def deactivate_vpn(profile: str) -> dict:
    policy.require("net.manage", name="vpn")
    return {"profile": profile, "result": _nmcli("connection", "down", profile).strip()}
