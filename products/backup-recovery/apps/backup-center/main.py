"""backup-center — local Restic backup lifecycle, run directly as the user."""

import json
import os
import subprocess

from yuos_sdk import policy  # noqa: E402
from yuos_sdk.credentials import load_credential  # noqa: E402


def _restic(repo: str, credential: str, *arguments: str) -> str:
    namespace, name = credential.split("/", 1)
    password, error = load_credential(name, namespace=namespace)
    if error:
        raise RuntimeError(error)
    result = subprocess.run(
        ["restic", "--repo", repo, *arguments],
        capture_output=True,
        text=True,
        env={**os.environ, "RESTIC_PASSWORD": password},
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _require(repo: str, credential: str, other: str | None = None) -> None:
    policy.require("data.backup", path=repo)
    if other is not None:
        policy.require("data.backup", path=other)
    policy.require("secret.read", name=credential)


def _require_confirmation(action: str, confirm: object) -> None:
    if confirm is not True:
        raise ValueError(f"{action} requires confirm=true")


def init_repository(repo: str, credential: str) -> dict:
    _require(repo, credential)
    return json.loads(_restic(repo, credential, "init", "--json"))


def snapshots(repo: str, credential: str) -> dict:
    _require(repo, credential)
    return {"repo": repo, "snapshots": json.loads(_restic(repo, credential, "snapshots", "--json"))}


def check(repo: str, credential: str) -> dict:
    _require(repo, credential)
    return {"repo": repo, "ok": True, "output": _restic(repo, credential, "check").strip()}


def backup(
    repo: str,
    source: str,
    credential: str,
    tag: str | None = None,
) -> dict:
    _require(repo, credential, source)
    tags = ["--tag", tag] if tag is not None else []
    output = _restic(repo, credential, "backup", "--json", *tags, "--", source)
    return json.loads(output.strip().splitlines()[-1])


def restore(
    repo: str,
    snapshot: str,
    destination: str,
    credential: str,
    confirm: bool,
) -> dict:
    _require_confirmation("restore", confirm)
    _require(repo, credential, destination)
    output = _restic(repo, credential, "restore", snapshot, "--target", destination)
    return {"repo": repo, "snapshot": snapshot, "destination": destination, "output": output.strip()}


def forget(
    repo: str,
    snapshot: str,
    credential: str,
    confirm: bool,
) -> dict:
    _require_confirmation("forget", confirm)
    _require(repo, credential)
    output = _restic(repo, credential, "forget", snapshot)
    return {"repo": repo, "snapshot": snapshot, "output": output.strip()}


def retention(
    repo: str,
    credential: str,
    keep_daily: int,
    keep_weekly: int,
    keep_monthly: int,
    confirm: bool,
) -> dict:
    _require_confirmation("retention", confirm)
    _require(repo, credential)
    output = _restic(
        repo, credential, "forget", "--prune",
        "--keep-daily", str(keep_daily),
        "--keep-weekly", str(keep_weekly),
        "--keep-monthly", str(keep_monthly),
    )
    return {"repo": repo, "output": output.strip()}