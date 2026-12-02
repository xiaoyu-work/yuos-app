"""event-center — system event history from the systemd journal."""

import json
import os
import subprocess

from yuos_sdk import policy  # noqa: E402


SOURCE_MATCHES = {
    "udev": ["--dmesg"],
    "systemd": ["_PID=1"],
    "journal": [],
    "storage": ["--dmesg", "--grep", r"I/O error|EXT4-fs|BTRFS|XFS|nvme|ata[0-9]|blk_update_request"],
    "security": ["SYSLOG_FACILITY=4", "SYSLOG_FACILITY=10"],
    "process": ["MESSAGE_ID=fc2e22bc6ee647b6b90729ab34a250b1"],
}


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _events(limit: int, *matches: str) -> list[dict]:
    output = _run([
        "journalctl", "--no-pager", "--quiet", "--output=json", "--reverse",
        "-n", str(limit), *matches,
    ])
    events = []
    for line in output.splitlines():
        entry = json.loads(line)
        events.append({
            "timestamp_us": int(entry["__REALTIME_TIMESTAMP"]),
            "priority": entry.get("PRIORITY"),
            "identifier": entry.get("SYSLOG_IDENTIFIER") or entry.get("_COMM"),
            "pid": entry.get("_PID"),
            "unit": entry.get("_SYSTEMD_UNIT"),
            "message": entry.get("MESSAGE"),
        })
    return events


def status() -> dict:
    policy.require("sys.events", name="observe")
    return {
        "sources": sorted(SOURCE_MATCHES),
        "journal": _run(["journalctl", "--disk-usage"]).strip(),
    }


def recent(limit: int = 100, source: str | None = None) -> dict:
    policy.require("sys.events", name="observe")
    events = _events(limit, *SOURCE_MATCHES[source or "journal"])
    return {"source": source, "events": events, "count": len(events)}


def watch_pid(pid: int) -> dict:
    policy.require("sys.events", name="observe")
    return {
        "pid": pid,
        "running": os.path.exists(f"/proc/{pid}"),
        "events": _events(100, f"_PID={pid}"),
    }