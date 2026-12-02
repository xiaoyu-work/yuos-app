"""security-center — read-only system security analysis from standard sources."""

import json
import os
import subprocess

from yuos_sdk import policy  # noqa: E402


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _read(path: str) -> str | None:
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8", errors="replace") as handle:
        return handle.read().strip()


def _journal(*matches: str) -> list[dict]:
    output = _run([
        "journalctl", "--no-pager", "--quiet", "--output=json", "--reverse",
        "-n", "100", *matches,
    ])
    return [
        {
            "timestamp_us": int(entry["__REALTIME_TIMESTAMP"]),
            "identifier": entry.get("SYSLOG_IDENTIFIER") or entry.get("_COMM"),
            "message": entry.get("MESSAGE"),
        }
        for entry in map(json.loads, output.splitlines())
    ]


def _auth() -> dict:
    return {"events": _journal("SYSLOG_FACILITY=4", "SYSLOG_FACILITY=10")}


def _ssh() -> dict:
    state = _run([
        "systemctl", "show", "--property=ActiveState,UnitFileState", "--", "ssh.service",
    ])
    config = _read("/etc/ssh/sshd_config") or ""
    return {
        "service": dict(line.split("=", 1) for line in state.splitlines() if "=" in line),
        "settings": [
            line.strip() for line in config.splitlines()
            if line.strip() and not line.lstrip().startswith("#")
        ],
    }


def _sudo() -> dict:
    members = {}
    for group in ("sudo", "wheel", "admin"):
        result = subprocess.run(["getent", "group", group], capture_output=True, text=True, check=False)
        if result.returncode == 0:
            members[group] = [name for name in result.stdout.strip().split(":")[3].split(",") if name]
    return {"groups": members}


def _mac() -> dict:
    return {
        "lsm": _read("/sys/kernel/security/lsm"),
        "apparmor_enabled": _read("/sys/module/apparmor/parameters/enabled") == "Y",
        "selinux_enforce": _read("/sys/fs/selinux/enforce"),
    }


def _ports() -> dict:
    listeners = []
    for line in _run(["ss", "--no-header", "--listening", "--tcp", "--udp", "--numeric", "--processes"]).splitlines():
        fields = line.split()
        listeners.append({
            "protocol": fields[0],
            "local": fields[4],
            "process": fields[6] if len(fields) > 6 else None,
        })
    return {"listening": listeners}


def _events() -> dict:
    return {"events": _journal("_TRANSPORT=audit")}


def _summary() -> dict:
    ssh = _ssh()
    return {
        "mac": _mac(),
        "ssh_active": ssh["service"].get("ActiveState"),
        "sudo": _sudo()["groups"],
        "listening_ports": len(_ports()["listening"]),
    }


ACTIONS = {
    "summary": _summary,
    "auth": _auth,
    "ssh": _ssh,
    "sudo": _sudo,
    "mac": _mac,
    "ports": _ports,
    "events": _events,
}


def _inspect(action: str) -> dict:
    policy.require("sys.security", name="audit")
    return ACTIONS[action]()


def summary() -> dict:
    return _inspect("summary")


def auth() -> dict:
    return _inspect("auth")


def ssh() -> dict:
    return _inspect("ssh")


def sudo() -> dict:
    return _inspect("sudo")


def mac() -> dict:
    return _inspect("mac")


def ports() -> dict:
    return _inspect("ports")


def events() -> dict:
    return _inspect("events")