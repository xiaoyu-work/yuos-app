"""Notify through the owner-scoped Yu OS Notification Service."""

from __future__ import annotations

import json
import os
import time

from yuos_sdk.kernel import call_json_with_stdin_binary


def _request(payload: dict) -> dict:
    deadline = time.time_ns() // 1_000_000 + 10_000
    return call_json_with_stdin_binary(
        os.environ.get("YUOS_KERNEL_BIN", "/usr/local/bin/yu"),
        ["__notifications", "request", "--request-stdin", "--deadline", str(deadline)],
        json.dumps(payload, ensure_ascii=False).encode("utf-8"),
        deadline_unix_ms=deadline,
    )


def send(message: str, urgent: bool = False) -> dict[str, object]:
    if not isinstance(message, str) or not 1 <= len(message) <= 4000:
        raise ValueError("message must contain 1..4000 characters")
    if not message.strip():
        raise ValueError("message must not be blank")
    return _request({"action": "send", "message": message, "urgent": urgent})


def list_notifications(limit: int = 20) -> dict[str, object]:
    if not isinstance(limit, int) or not 1 <= limit <= 100:
        raise ValueError("limit must be 1..100")
    return _request({"action": "list", "limit": limit})
