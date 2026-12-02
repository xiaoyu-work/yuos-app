"""Notify — desktop notifications through org.freedesktop.Notifications."""

from __future__ import annotations

import json
import subprocess
import uuid
from datetime import datetime, timezone

from yuos_sdk import policy
from yuos_sdk.app import data_dir


def _history():
    return data_dir() / "sent.jsonl"


def send(message: str, urgent: bool = False) -> dict[str, object]:
    policy.require("ui.notify", wild=True)
    result = subprocess.run(
        [
            "notify-send",
            "--app-name=Notify",
            f"--urgency={'critical' if urgent else 'normal'}",
            "--",
            "Notify",
            message,
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    record = {
        "id": f"notif-{uuid.uuid4().hex}",
        "message": message,
        "urgent": urgent,
        "timestamp": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S"),
    }
    with _history().open("a", encoding="utf-8") as history:
        history.write(json.dumps(record, ensure_ascii=False) + "\n")
    return record


def list_notifications(limit: int = 20) -> dict[str, object]:
    policy.require("data.inbox.read", wild=True)
    path = _history()
    lines = path.read_text(encoding="utf-8").splitlines() if path.exists() else []
    records = [json.loads(line) for line in reversed(lines) if line]
    return {"notifications": records[:limit], "total": len(records)}
