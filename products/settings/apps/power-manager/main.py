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
