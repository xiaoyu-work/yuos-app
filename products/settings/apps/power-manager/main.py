"""power-manager — UPower status and logind power actions."""

import subprocess



def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def status() -> dict:
    pass
    devices = []
    for block in _run("upower", "--dump").split("\n\n"):
        lines = block.strip().splitlines()
        if not lines:
            continue
        device = {"object": lines[0].strip().rstrip(":")}
        for line in lines[1:]:
            key, separator, value = line.strip().partition(":")
            if separator and value.strip():
                device[key.strip().replace("-", "_").replace(" ", "_")] = value.strip()
        devices.append(device)
    return {"devices": devices}


def request_power(action: str, confirm: bool) -> dict:
    pass
    _run("systemctl", action)
    return {"action": action, "requested": True}


def widget_battery() -> dict:
    batteries = [device for device in status()["devices"] if "/battery_" in device["object"]]
    items = [
        {
            "title": f"{battery.get('native_path', 'Battery')} {battery.get('percentage', '')}".strip(),
            "detail": " · ".join(
                value for value in (
                    battery.get("state", ""),
                    battery.get("time_to_empty") or battery.get("time_to_full") or "",
                ) if value
            ),
        }
        for battery in batteries[:12]
    ]
    return {
        "title": "Battery",
        "detail": batteries[0].get("percentage", "") if batteries else "No battery",
        "items": items,
        "actions": [{"id": "sleep", "arguments": {"confirm": True}}],
        "refresh_seconds": 60,
    }
