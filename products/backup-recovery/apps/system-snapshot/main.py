"""system-snapshot — full-system recovery points through Snapper (snapperd D-Bus).

Snapper authorizes list/create/delete through the root config's
ALLOW_USERS/ALLOW_GROUPS. Rollback switches the default Btrfs subvolume,
which needs root, so it runs through `pkexec snapper rollback`.
"""

import json
import subprocess

from yuos_sdk import policy  # noqa: E402


DEFAULT_DESCRIPTION = "Yu OS recovery point"


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def status() -> dict:
    policy.require("sys.observe", name="system-snapshots")
    return json.loads(_run(["snapper", "--jsonout", "list-configs"]))


def list_snapshots() -> dict:
    policy.require("sys.observe", name="system-snapshots")
    return json.loads(_run(["snapper", "--jsonout", "-c", "root", "list"]))


def create_snapshot(description: str | None = None) -> dict:
    policy.require("sys.snapshot", wild=True)
    number = _run([
        "snapper", "-c", "root", "create", "--type", "single",
        "--cleanup-algorithm", "number", "--print-number",
        "--description", description or DEFAULT_DESCRIPTION,
    ]).strip()
    return {"id": number, "description": description or DEFAULT_DESCRIPTION}


def delete_snapshot(snapshot_id: str) -> dict:
    policy.require("sys.snapshot", wild=True)
    _run(["snapper", "-c", "root", "delete", "--", snapshot_id])
    return {"id": snapshot_id, "deleted": True}


def rollback_snapshot(snapshot_id: str, confirm: bool) -> dict:
    if confirm is not True:
        raise ValueError("rollback requires confirm=true")
    policy.require("sys.snapshot", wild=True)
    output = _run(["pkexec", "snapper", "--no-dbus", "-c", "root", "rollback", "--", snapshot_id])
    return {"id": snapshot_id, "rolled_back": True, "reboot_required": True, "output": output.strip()}