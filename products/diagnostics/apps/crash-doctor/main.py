"""crash-doctor — coredump and crash correlation from systemd-coredump and the journal."""

import json
import subprocess

from yuos_sdk import policy  # noqa: E402


COREDUMP_MESSAGE_ID = "fc2e22bc6ee647b6b90729ab34a250b1"


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _journal(since_minutes: int, limit: int, *matches: str) -> list[dict]:
    output = _run([
        "journalctl", "--no-pager", "--quiet", "--output=json", "--reverse",
        "--since", f"-{since_minutes}min", "-n", str(limit), *matches,
    ])
    return [json.loads(line) for line in output.splitlines() if line]


def _coredumps(since_minutes: int, limit: int) -> list[dict]:
    return [
        {
            "id": f"{entry['_BOOT_ID']}:{entry['COREDUMP_PID']}:{entry['COREDUMP_TIMESTAMP']}",
            "pid": int(entry["COREDUMP_PID"]),
            "uid": entry.get("COREDUMP_UID"),
            "signal": entry.get("COREDUMP_SIGNAL_NAME") or entry.get("COREDUMP_SIGNAL"),
            "comm": entry.get("COREDUMP_COMM"),
            "exe": entry.get("COREDUMP_EXE"),
            "command_line": entry.get("COREDUMP_CMDLINE"),
            "unit": entry.get("COREDUMP_UNIT"),
            "user_unit": entry.get("COREDUMP_USER_UNIT"),
            "timestamp_us": int(entry["COREDUMP_TIMESTAMP"]),
        }
        for entry in _journal(since_minutes, limit, f"MESSAGE_ID={COREDUMP_MESSAGE_ID}")
    ]


def recent(since_minutes: int = 60, limit: int = 20) -> dict:
    policy.require("sys.crash", name="system")
    coredumps = _coredumps(since_minutes, limit)
    return {"window_minutes": since_minutes, "coredumps": coredumps, "count": len(coredumps)}


def diagnose(since_minutes: int = 60, limit: int = 20) -> dict:
    policy.require("sys.crash", name="system")
    coredumps = _coredumps(since_minutes, limit)
    events = [
        {
            "timestamp_us": int(entry["__REALTIME_TIMESTAMP"]),
            "priority": entry.get("PRIORITY"),
            "identifier": entry.get("SYSLOG_IDENTIFIER") or entry.get("_COMM"),
            "unit": entry.get("_SYSTEMD_UNIT"),
            "message": entry.get("MESSAGE"),
        }
        for entry in _journal(since_minutes, limit * 20, "--priority=0..3")
    ]
    return {
        "window_minutes": since_minutes,
        "summary": f"{len(coredumps)} coredump(s), {len(events)} error-level journal event(s)",
        "coredumps": coredumps,
        "events": events,
    }


def backtrace(coredump_id: str) -> dict:
    policy.require("sys.crash", name="system")
    boot_id, pid, timestamp = coredump_id.split(":")
    info = _run([
        "coredumpctl", "info", "--no-pager",
        f"_BOOT_ID={boot_id}", f"COREDUMP_PID={pid}", f"COREDUMP_TIMESTAMP={timestamp}",
    ])
    return {"id": coredump_id, "info": info}