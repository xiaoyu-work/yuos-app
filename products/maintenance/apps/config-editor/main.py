"""config-editor — validated /etc edits with owner-held backups.

Writes to /etc need root; there is no standard D-Bus service for arbitrary
configuration files, so apply/restore run one `pkexec` step that polkit
authorizes (org.freedesktop.policykit.exec).
"""

import json
import os
import stat
import subprocess
import uuid

from yuos_sdk import policy  # noqa: E402
from yuos_sdk.app import data_dir  # noqa: E402


APPLY_SCRIPT = 'set -e; if [ -e "$1" ]; then cp -a -- "$1" "$2"; fi; cp -- "$3" "$1"'
RESTORE_SCRIPT = 'set -e; if [ -e "$2" ]; then cp -a -- "$2" "$1"; else rm -f -- "$1"; fi'


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _backups():
    path = data_dir() / "config-backups"
    path.mkdir(mode=0o700, exist_ok=True)
    return path


def _validator(target: str) -> list[str] | None:
    if target == "/etc/sudoers" or target.startswith("/etc/sudoers.d/"):
        return ["visudo", "-c", "-f"]
    if target == "/etc/ssh/sshd_config" or target.startswith("/etc/ssh/sshd_config.d/"):
        return ["sshd", "-t", "-f"]
    if target == "/etc/fstab":
        return ["findmnt", "--verify", "--tab-file"]
    if target.endswith(".sh"):
        return ["sh", "-n"]
    return None


def _validate(target: str, source: str) -> dict:
    if target.endswith(".json"):
        try:
            with open(source, encoding="utf-8") as handle:
                json.load(handle)
        except ValueError as error:
            return {"valid": False, "validator": "json", "output": str(error)}
        return {"valid": True, "validator": "json", "output": ""}
    command = _validator(target)
    if command is None:
        return {"valid": True, "validator": None, "output": ""}
    result = subprocess.run([*command, source], capture_output=True, text=True, check=False)
    return {
        "valid": result.returncode == 0,
        "validator": command[0],
        "output": (result.stdout + result.stderr).strip(),
    }


def _require_confirmation(action: str, confirm: object) -> None:
    if confirm is not True:
        raise ValueError(f"{action} requires confirm=true")


def inspect(target: str) -> dict:
    policy.require("sys.config", path=target)
    info = os.stat(target)
    command = _validator(target)
    return {
        "target": target,
        "size": info.st_size,
        "mode": oct(stat.S_IMODE(info.st_mode)),
        "uid": info.st_uid,
        "gid": info.st_gid,
        "validator": "json" if target.endswith(".json") else command and command[0],
    }


def validate(target: str, source: str) -> dict:
    policy.require("sys.config", path=target)
    policy.require("fs.read", path=source)
    return {"target": target, "source": source, **_validate(target, source)}


def apply(target: str, source: str, confirm: bool) -> dict:
    _require_confirmation("apply", confirm)
    policy.require("sys.config", path=target)
    policy.require("fs.read", path=source)
    validation = _validate(target, source)
    if not validation["valid"]:
        raise RuntimeError(validation["output"] or f"{target} failed validation")
    token = uuid.uuid4().hex
    backups = _backups()
    (backups / f"{token}.json").write_text(json.dumps({"target": target}), encoding="utf-8")
    _run(["pkexec", "/bin/sh", "-c", APPLY_SCRIPT, "sh", target, str(backups / token), source])
    return {"target": target, "backup_token": token, "validation": validation}


def restore(target: str, backup_token: str, confirm: bool) -> dict:
    _require_confirmation("restore", confirm)
    policy.require("sys.config", path=target)
    backups = _backups()
    record = json.loads((backups / f"{backup_token}.json").read_text(encoding="utf-8"))
    if record["target"] != target:
        raise ValueError(f"backup {backup_token} belongs to {record['target']}")
    _run(["pkexec", "/bin/sh", "-c", RESTORE_SCRIPT, "sh", target, str(backups / backup_token)])
    return {"target": target, "backup_token": backup_token, "restored": True}