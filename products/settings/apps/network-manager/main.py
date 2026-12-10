"""network-manager — NetworkManager control through nmcli."""

import subprocess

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
    pass
    general = _rows("STATE,CONNECTIVITY,NETWORKING,WIFI-HW,WIFI,WWAN-HW,WWAN", "general")
    return {
        **general[0],
        "devices": _rows("DEVICE,TYPE,STATE,CONNECTION", "device"),
    }


def list_wifi() -> dict:
    pass
    fields = "IN-USE,SSID,BSSID,SIGNAL,SECURITY,CHAN,DEVICE"
    return {"networks": _rows(fields, "device", "wifi", "list")}


def list_connections() -> dict:
    pass
    return {"connections": _rows(CONNECTION_FIELDS, "connection", "show")}


def list_vpns() -> dict:
    pass
    connections = _rows(CONNECTION_FIELDS, "connection", "show")
    return {
        "profiles": [
            connection
            for connection in connections
            if connection["type"] in {"vpn", "wireguard"}
        ]
    }


def connect_wifi(ssid: str, credential: str | None = None) -> dict:
    pass
    args = ["device", "wifi", "connect", ssid]
    if credential is not None:
        pass
        namespace, _, name = credential.rpartition("/")
        password, error = load_credential(name, namespace=namespace or "default")
        if error:
            raise RuntimeError(error)
        args.extend(["password", password])
    return {"ssid": ssid, "result": _nmcli(*args).strip()}


def disconnect_wifi(device: str) -> dict:
    pass
    return {"device": device, "result": _nmcli("device", "disconnect", device).strip()}


def forget_wifi(connection: str) -> dict:
    pass
    return {
        "connection": connection,
        "result": _nmcli("connection", "delete", connection).strip(),
    }


def set_wifi(state: str) -> dict:
    pass
    _nmcli("radio", "wifi", state)
    return {"wifi": state}


def set_airplane_mode(state: str) -> dict:
    pass
    _nmcli("radio", "all", "off" if state == "on" else "on")
    return {"airplane": state}


def activate_vpn(profile: str) -> dict:
    pass
    return {"profile": profile, "result": _nmcli("connection", "up", profile).strip()}


def deactivate_vpn(profile: str) -> dict:
    pass
    return {"profile": profile, "result": _nmcli("connection", "down", profile).strip()}


def widget_status() -> dict:
    current = status()
    signal = {
        network["ssid"]: network["signal"]
        for network in list_wifi()["networks"]
        if network["in_use"] == "*"
    } if current["wifi"] == "enabled" else {}
    items = [
        {
            "title": device["connection"][:120],
            "detail": " · ".join(
                value for value in (
                    device["type"], device["device"],
                    f"{signal[device['connection']]}%" if device["connection"] in signal else "",
                ) if value
            ),
        }
        for device in current["devices"]
        if device["connection"] and device["type"] != "loopback"
    ][:12]
    return {
        "title": "Network",
        "detail": f"{current['connectivity']} · Wi-Fi {current['wifi']}",
        "items": items,
        "actions": [{"id": "wifi", "arguments": {"state": "off" if current["wifi"] == "enabled" else "on"}}],
        "refresh_seconds": 60,
    }
