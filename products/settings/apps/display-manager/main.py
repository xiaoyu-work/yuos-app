"""display-manager — Hyprland output control through hyprctl and logind backlight."""

import json
import subprocess
import uuid
from pathlib import Path

from yuos_sdk import policy
from yuos_sdk.app import data_dir


TRANSFORMS = (
    "normal",
    "rotate90",
    "rotate180",
    "rotate270",
    "flipped",
    "flipped90",
    "flipped180",
    "flipped270",
)
ADAPTIVE_SYNC = {"false": 0, "true": 1, "automatic": 2}
BACKLIGHTS = Path("/sys/class/backlight")


def _run(*argv: str) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _monitors() -> list[dict]:
    return json.loads(_run("hyprctl", "-j", "monitors", "all"))


def _backlights() -> list[dict]:
    return [
        {
            "name": path.name,
            "brightness": int((path / "brightness").read_text()),
            "max_brightness": int((path / "max_brightness").read_text()),
        }
        for path in sorted(BACKLIGHTS.glob("*"))
    ]


def _rule(monitor: dict, monitors: list[dict]) -> str:
    """Render one Hyprland `monitor=` rule from `hyprctl -j monitors` state."""
    if monitor["disabled"]:
        return f"{monitor['name']},disable"
    mode = "preferred"
    if monitor["width"]:
        mode = f"{monitor['width']}x{monitor['height']}"
        if monitor["refreshRate"]:
            mode += f"@{float(monitor['refreshRate']):.3f}"
    rule = (
        f"{monitor['name']},{mode},{monitor['x']}x{monitor['y']},{float(monitor['scale']):g},"
        f"transform,{monitor['transform']},vrr,{int(monitor['vrr'])}"
    )
    names = {str(item["id"]): item["name"] for item in monitors}
    if monitor.get("mirrorOf", "none") in names:
        rule += f",mirror,{names[monitor['mirrorOf']]}"
    return rule


def _keyword_monitor(rule: str) -> None:
    output = _run("hyprctl", "keyword", "monitor", rule).strip()
    if output != "ok":
        raise RuntimeError(output)


def _set_brightness(backlight: str, value: int) -> None:
    _run(
        "busctl", "call", "org.freedesktop.login1",
        "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session",
        "SetBrightness", "ssu", "backlight", backlight, str(value),
    )


def _backup() -> str:
    token = uuid.uuid4().hex
    monitors = _monitors()
    state = {
        "rules": [_rule(monitor, monitors) for monitor in monitors],
        "backlights": {item["name"]: item["brightness"] for item in _backlights()},
    }
    (data_dir() / f"display-{token}.json").write_text(json.dumps(state))
    return token


def _apply(rules: list[str]) -> dict:
    token = _backup()
    for rule in rules:
        _keyword_monitor(rule)
    return {"applied": rules, "backup_token": token}


def _monitor(monitors: list[dict], name: str) -> dict:
    for monitor in monitors:
        if monitor["name"] == name:
            return monitor
    raise RuntimeError(f"output {name} not found")


def _change(output: str, **changes) -> dict:
    monitors = _monitors()
    return _apply([_rule({**_monitor(monitors, output), **changes}, monitors)])


def _manage() -> None:
    policy.require("device.display", name="manage")


def status() -> dict:
    policy.require("sys.observe", name="display")
    return {"outputs": _monitors(), "backlights": _backlights()}


def enable(output: str) -> dict:
    _manage()
    return _change(output, disabled=False)


def disable(output: str) -> dict:
    _manage()
    return _change(output, disabled=True)


def mirror(output: str, source_output: str) -> dict:
    _manage()
    source = _monitor(_monitors(), source_output)
    return _change(output, mirrorOf=str(source["id"]))


def position(output: str, x: int, y: int) -> dict:
    _manage()
    return _change(output, x=x, y=y)


def mode(
    output: str,
    width: int,
    height: int,
    adaptive_sync: str | None = None,
    refresh: float | None = None,
    scale: float | None = None,
    x: int | None = None,
    y: int | None = None,
    transform: str | None = None,
) -> dict:
    _manage()
    changes = {"width": width, "height": height, "refreshRate": refresh}
    if adaptive_sync is not None:
        changes["vrr"] = ADAPTIVE_SYNC[adaptive_sync]
    if scale is not None:
        changes["scale"] = scale
    if x is not None and y is not None:
        changes.update(x=x, y=y)
    if transform is not None:
        changes["transform"] = TRANSFORMS.index(transform)
    return _change(output, **changes)


def scale(output: str, scale: float) -> dict:
    _manage()
    return _change(output, scale=scale)


def apply_layout(source: str, confirm: bool) -> dict:
    """Apply every `monitor = ...` rule from a Hyprland config snippet."""
    _manage()
    policy.require("fs.read", path=source)
    rules = [
        line.split("=", 1)[1].strip()
        for line in Path(source).read_text().splitlines()
        if line.strip().startswith("monitor") and "=" in line
    ]
    return _apply(rules)


def brightness(backlight: str, percent: int) -> dict:
    _manage()
    maximum = int((BACKLIGHTS / backlight / "max_brightness").read_text())
    token = _backup()
    _set_brightness(backlight, round(maximum * percent / 100))
    return {"backlight": backlight, "percent": percent, "backup_token": token}


def restore(backup_token: str, confirm: bool) -> dict:
    _manage()
    state = json.loads((data_dir() / f"display-{backup_token.lower()}.json").read_text())
    for rule in state["rules"]:
        _keyword_monitor(rule)
    for backlight, value in state["backlights"].items():
        _set_brightness(backlight, value)
    return {"restored": backup_token, "applied": state["rules"]}
