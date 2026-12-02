"""systemd — service control through systemd's D-Bus API (systemctl)."""

import subprocess

from yuos_sdk import policy  # noqa: E402


STATUS_PROPERTIES = (
    "Id,Description,LoadState,ActiveState,SubState,UnitFileState,"
    "MainPID,ExecMainStatus,ActiveEnterTimestamp,FragmentPath"
)


def _systemctl(*arguments: str) -> str:
    result = subprocess.run(
        ["systemctl", "--no-pager", *arguments], capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _show(unit: str) -> dict:
    output = _systemctl("show", f"--property={STATUS_PROPERTIES}", "--", unit)
    return dict(line.split("=", 1) for line in output.splitlines() if "=" in line)


def status(unit: str) -> dict:
    policy.require("sys.observe", name=unit)
    return _show(unit)


def control(action: str, unit: str) -> dict:
    policy.require("sys.service", name=unit)
    _systemctl(action, "--", unit)
    return {"action": action, "unit": unit, "status": _show(unit)}