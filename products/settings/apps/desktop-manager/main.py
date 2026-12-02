"""desktop-manager — Hyprland window discovery and control through hyprctl."""

import json
import os
import subprocess
import tempfile
import time

from yuos_sdk import policy


def _hyprctl(*args: str) -> str:
    result = subprocess.run(
        ["hyprctl", *args], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _dispatch(*args: str) -> None:
    output = _hyprctl("dispatch", *args).strip()
    if output != "ok":
        raise RuntimeError(output)


def _clients() -> list[dict]:
    return json.loads(_hyprctl("-j", "clients"))


def _launch(*argv: str) -> None:
    # The launched App inherits our stdio, so wait for the launcher process
    # only and collect its stderr in a file rather than a pipe.
    with tempfile.TemporaryFile() as errors:
        code = subprocess.run(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=errors,
            check=False,
        ).returncode
        if code != 0:
            errors.seek(0)
            raise RuntimeError(errors.read().decode(errors="replace").strip())


def list_windows() -> dict:
    policy.require("sys.observe", name="desktop")
    return {
        "windows": [
            {
                "identifier": client["address"],
                "app_id": client["class"],
                "title": client["title"],
                "pid": client["pid"],
                "workspace": client["workspace"]["name"],
                "focused": client["focusHistoryID"] == 0,
            }
            for client in _clients()
        ]
    }


def focus_window(identifier: str) -> dict:
    policy.require("desktop.window", name="control")
    _dispatch("focuswindow", f"address:{identifier}")
    return {"identifier": identifier, "focused": True}


def close_window(identifier: str) -> dict:
    policy.require("desktop.window", name="control")
    _dispatch("closewindow", f"address:{identifier}")
    return {"identifier": identifier, "closed": True}


def restart_application(identifier: str, app_id: str) -> dict:
    policy.require("desktop.window", name="control")
    policy.require("desktop.launch", name=app_id)
    windows = [client for client in _clients() if client["class"] == app_id]
    if identifier not in {client["address"] for client in windows}:
        raise RuntimeError(f"window {identifier} does not belong to {app_id}")
    for client in windows:
        _dispatch("closewindow", f"address:{client['address']}")
    pids = {client["pid"] for client in windows}
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and any(
        os.path.exists(f"/proc/{pid}") for pid in pids
    ):
        time.sleep(0.1)
    _launch("gtk-launch", app_id)
    return {"identifier": identifier, "app_id": app_id, "restarted": True}
