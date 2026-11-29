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


class TestStandaloneYuMail(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = self.temp.name
        self.env_patch = patch.dict(os.environ, {"YUOS_DATA_DIR": self.root})
        self.env_patch.start()
        self.policy_patch = patch.object(email.policy, "require")
        self.require = self.policy_patch.start()
        self.memory_patch = patch.object(email.memory, "remember")
        self.remember = self.memory_patch.start()
        self.events_patch = patch.object(email.events, "publish")
        self.publish = self.events_patch.start()
        self.addCleanup(patch.stopall)
        self.addCleanup(self.temp.cleanup)

    def test_accounts_bootstrap_folders_send_list_search_read_and_move(self):
        accounts_res = email.run("accounts", [])
        self.assertEqual(accounts_res["backend"], "yuos-mail")
        self.assertEqual(accounts_res["accounts"][0]["id"], DEFAULT_ACCOUNT)
        self.assertTrue(accounts_res["accounts"][0]["can_send"])

        added = email.run("accounts", ["--email=alice@example.com", "--name=Alice"])
        self.assertEqual(added["account"]["id"], ALICE)
        self.assertEqual(len(added["accounts"]), 2)

        folders = email.run("folders", [f"--account={DEFAULT_ACCOUNT}"])["folders"]
        self.assertEqual([item["id"] for item in folders], ["INBOX", "Drafts", "Sent", "Archive", "Trash"])

        sent = email.run("send", [
            f"--account={ALICE}",
            "--to=local@yuos.local",
            "--subject=Atlas launch plan",
            "--body=Please confirm Thursday rollout.",
        ])
        self.assertTrue(sent["sent"])
        self.assertIn("mail-message", sent["object"])
        self.remember.assert_called_once()

        inbox = email.run("list", [f"--account={DEFAULT_ACCOUNT}", "--unread=true"])
        self.assertEqual(len(inbox["messages"]), 1)
        msg_id = inbox["messages"][0]["id"]
        self.assertIn("mail-message", inbox["messages"][0]["object"])

        found = email.run("search", [f"--account={DEFAULT_ACCOUNT}", "--query=Thursday"])
        self.assertEqual([m["id"] for m in found["messages"]], [msg_id])

        full = email.run("read", [f"--account={DEFAULT_ACCOUNT}", f"--id={msg_id}"])
        self.assertEqual(full["body"], "Please confirm Thursday rollout.")
        resolved = email.run("native_message", [f"--id={msg_id}"])
        self.assertEqual(resolved["body"], full["body"])

        moved = email.run("move", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--id={msg_id}",
            "--folder=Archive",
            "--mark-read=true",
        ])
        self.assertEqual(moved["folder"], "Archive")
        self.assertFalse(moved["unread"])
        self.assertEqual(email.run("list", [f"--account={DEFAULT_ACCOUNT}", "--folder=INBOX"])["messages"], [])
        self.assertEqual(len(email.run("list", [f"--account={DEFAULT_ACCOUNT}", "--folder=Archive"])["messages"]), 1)

    def test_invalid_arguments_and_cross_account_references_fail_closed(self):
        email.run("accounts", ["--email=alice@example.com"])
        msg_ref = email.encode_message_id(ALICE, "INBOX", "<msg1@yuos.local>")
        for command, args in [
            ("list", []),
            ("read", [f"--account={DEFAULT_ACCOUNT}", f"--id={msg_ref}"]),
            ("send", ["--provider=gmail", "--to=a@b.invalid", "--subject=Hi", "--body=Hello"]),
        ]:
            self.assertIn("error", email.run(command, args))

    def test_draft_save_review_conflict_and_confirmed_send(self):
        email.run("accounts", ["--email=alice@example.com"])
        saved = email.run("draft_save", [
            f"--account={DEFAULT_ACCOUNT}",
            "--to=alice@example.com",
            "--subject=Wednesday review",
            "--body=Initial draft",
        ])
        draft_id = saved["draft"]["id"]
        review = saved["draft"]["review"]
        self.assertIn("mail-draft", saved["draft"]["object"])

        inspected = email.run("native_draft", [f"--id={draft_id}"])
        self.assertEqual(inspected["draft"]["review"], review)

        missing_src = email.run("draft_save", [
            f"--account={ALICE}",
            f"--id={draft_id}",
            "--to=alice@example.com",
            "--subject=Updated",
            "--body=Body",
        ])
        self.assertIn("source-account", missing_src["error"])

        unconfirmed = email.run("draft_send", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--sender-account={ALICE}",
            f"--id={draft_id}",
            f"--review={review}",
            "--confirm=false",
        ])
        self.assertIn("error", unconfirmed)

        stale = email.run("draft_send", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--sender-account={ALICE}",
            f"--id={draft_id}",
            "--review=sha256:" + "0" * 64,
            "--confirm=true",
        ])
        self.assertTrue(stale["conflicted"])

        sent = email.run("draft_send", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--sender-account={ALICE}",
            f"--id={draft_id}",
            f"--review={review}",
            "--confirm=true",
        ])
        self.assertTrue(sent["sent"])
        self.assertTrue(sent["draft_removed"])
        self.assertEqual(
            email.run("list", [f"--account={DEFAULT_ACCOUNT}", "--folder=Drafts"])["messages"],
            [],
        )

    def test_attachments_save_exclusively_without_exposing_raw_bytes(self):
        stored = email.store_incoming_message(
            DEFAULT_ACCOUNT,
            sender="Sam <sam@example.com>",
            to="local@yuos.local",
            subject="Walkthrough notes",
            body="Attached notes.",
            attachments=[{"part_id": "1.2", "name": "notes.txt", "content_type": "text/plain", "content": b"hello!"}],
        )
        out_path = os.path.realpath(os.path.join(self.root, "notes.txt"))
        downloaded = email.run("attachment_download", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--id={stored['id']}",
            "--attachment=1.2",
            f"--output={out_path}",
        ])
        self.assertNotIn("error", downloaded)
        self.assertNotIn("data", downloaded)
        self.assertEqual(downloaded["bytes"], 6)
        self.assertEqual(Path(out_path).read_bytes(), b"hello!")

        meta = email.run("attachment_file", [f"--path={out_path}"])
        self.assertEqual(meta["size"], 6)

        overwrite = email.run("attachment_download", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--id={stored['id']}",
            "--attachment=1.2",
            f"--output={out_path}",
        ])
        self.assertIn("error", overwrite)

        traversal = email.run("attachment_download", [
            f"--account={DEFAULT_ACCOUNT}",
            f"--id={stored['id']}",
            "--attachment=../../other",
            f"--output={os.path.realpath(os.path.join(self.root, 'other.txt'))}",
        ])
        self.assertIn("error", traversal)

    def test_request_id_receipt_and_indeterminate_transport_failure(self):
        email.run("accounts", [])
        request_id = str(uuid.uuid4())
        args = [
            f"--account={DEFAULT_ACCOUNT}",
            "--to=alice@example.com",
            "--subject=Report",
            "--body=Review this",
            f"--request-id={request_id}",
        ]
        first = email.run("send", args)
        second = email.run("send", args)
        self.assertEqual(first["id"], second["id"])
        sent_list = email.run("list", [f"--account={DEFAULT_ACCOUNT}", "--folder=Sent"])["messages"]
        self.assertEqual(len(sent_list), 1)

        mismatch = email.run("send", [*args[:-1], "--cc=other@example.com", args[-1]])
        self.assertIn("different Mail operation", mismatch["error"])

        fail_id = str(uuid.uuid4())
        with patch.object(email.transport, "send_remote", side_effect=RuntimeError("accepted outcome unknown")) as remote:
            fail_args = [
                f"--account={DEFAULT_ACCOUNT}",
                "--to=alice@example.com",
                "--subject=Retry test",
                "--body=Body",
                f"--request-id={fail_id}",
            ]
            self.assertTrue(email.run("send", fail_args)["indeterminate"])
            self.assertTrue(email.run("send", fail_args)["indeterminate"])
            remote.assert_called_once()

    def test_sync_baseline_and_cursor_advance_only_after_event_publication(self):
        email.store_incoming_message(
            DEFAULT_ACCOUNT,
            sender="a@example.com",
            to="local@yuos.local",
            subject="Existing",
            body="Before baseline",
        )
        first = email.run("sync", [f"--account={DEFAULT_ACCOUNT}"])
        self.assertTrue(first["initialised"])
        self.assertEqual(first["events_emitted"], 0)
        self.publish.assert_not_called()

        arrived = email.store_incoming_message(
            DEFAULT_ACCOUNT,
            sender="b@example.com",
            to="local@yuos.local",
            subject="New arrival",
            body="After baseline",
        )
        self.publish.side_effect = RuntimeError("event bus offline")
        failed = email.run("sync", [f"--account={DEFAULT_ACCOUNT}"])
        self.assertIn("error", failed)

        self.publish.side_effect = None
        recovered = email.run("sync", [f"--account={DEFAULT_ACCOUNT}"])
        self.assertFalse(recovered["initialised"])
        self.assertEqual(recovered["events_emitted"], 1)
        self.assertEqual(self.publish.call_args.kwargs["payload"]["account"], DEFAULT_ACCOUNT)
        self.assertEqual(self.publish.call_args.kwargs["payload"]["object"], arrived["object"])


if __name__ == "__main__":
    unittest.main()
