from __future__ import annotations

import json
from pathlib import Path
from unittest.mock import patch

from test_support import load_local_module

APP = Path(__file__).parent
notify = load_local_module(APP / "main.py", "yuos_test_notify_main")




def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))


def test_send_and_list_use_owner_scoped_notification_service():
    with patch.object(notify, "call_json_with_stdin_binary") as call:
        call.side_effect = [
            {"id": "notif-123", "message": "hello", "urgent": True, "timestamp": "2026-12-11T22:00:00"},
            {"notifications": [], "total": 0},
        ]
        sent = notify.send("hello", urgent=True)
        history = notify.list_notifications(5)

    assert sent["id"] == "notif-123"
    assert history == {"notifications": [], "total": 0}
    assert call.call_count == 2
    for args, kwargs in (call.call_args_list[0], call.call_args_list[1]):
        assert args[1][:4] == ["__notifications", "request", "--request-stdin", "--deadline"]
        assert kwargs["deadline_unix_ms"] > 0
    assert call.call_args_list[0].args[2] == b'{"action": "send", "message": "hello", "urgent": true}'
    assert call.call_args_list[1].args[2] == b'{"action": "list", "limit": 5}'


def test_send_rejects_empty_notification():
    try:
        notify.send("")
    except ValueError as error:
        assert "1..4000" in str(error)
    else:
        raise AssertionError("empty notification was accepted")
