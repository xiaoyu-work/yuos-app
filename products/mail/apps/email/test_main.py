"""Headless standalone Yu Mail contracts; no Thunderbird, GUI or live models."""

import json
import os
from pathlib import Path
import tempfile
import unittest
import uuid
from unittest.mock import patch

from test_support import load_local_module


email = load_local_module(
    Path(__file__).with_name("main.py"), "yuos_test_email_main", clear_modules=("_shared", "transport"),
)
DEFAULT_ACCOUNT = email.DEFAULT_ACCOUNT_ID
ALICE = f"{email.DEFAULT_PROFILE}:alice_example_com"




if __name__ == "__main__":
    unittest.main()


def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))


def test_invite_response_requests_os_calendar_write_with_mailbox_and_organizer():
    ics = (
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n"
        "UID:invite-test\r\nDTSTART:20261213T180000Z\r\n"
        "DTEND:20261213T183000Z\r\nSUMMARY:Invite test\r\n"
        "ORGANIZER:mailto:organizer@example.com\r\n"
        "END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
    with tempfile.TemporaryDirectory() as data_dir:
        with patch.dict(os.environ, {"YUOS_DATA_DIR": data_dir}):
            email.store_incoming_message(
                DEFAULT_ACCOUNT,
                sender="Organizer <organizer@example.com>",
                to="local@yuos.local",
                subject="Invitation",
                body="Please see attached",
                rfc_message_id="<invite-test@yuos.local>",
                attachments=[{
                    "name": "invite.ics",
                    "content_type": "text/calendar",
                    "content": ics,
                }],
            )
            message_id = email.encode_message_id(
                DEFAULT_ACCOUNT, "INBOX", "<invite-test@yuos.local>",
            )
            with patch.object(
                email.calendar,
                "apply_invitation",
                return_value={"status": "approval_required", "approval_id": "ap-test"},
            ) as apply:
                result = email.cmd_invite_respond([
                    f"--account={DEFAULT_ACCOUNT}",
                    f"--id={message_id}",
                    "--response=accept",
                ])

    assert result == {"status": "approval_required", "approval_id": "ap-test"}
    apply.assert_called_once_with(
        ics,
        source_mailbox="local@yuos.local",
        organizer="organizer@example.com",
        response="accept",
        approval_id=None,
    )
