"""Standalone headless-capable Yu Mail engine (SQLite + IMAP/SMTP/Himalaya)."""

from __future__ import annotations

import argparse
import base64
from contextlib import contextmanager
from datetime import datetime, timezone
from email.utils import getaddresses, make_msgid
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import stat
import subprocess
import fcntl
import sys
import time
import uuid

_HERE = Path(__file__).resolve().parent
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from yuos_sdk.atomic import atomic_create_bytes, atomic_write_json, _fsync_dir  # noqa: E402
from yuos_sdk.paths import safe_realpath  # noqa: E402
import transport  # noqa: E402
from yuos_sdk import ai, app_calls, events, kernel  # noqa: E402
from yuos_sdk.objects import format_reference  # noqa: E402

_IS_POSIX = os.name != "nt" and hasattr(os, "geteuid")
_O_NOFOLLOW = getattr(os, "O_NOFOLLOW", 0)

MAX_ATTACHMENT_BYTES = 16 * 1024 * 1024
MAX_BODY_BYTES = 256 * 1024
DEFAULT_PROFILE = "00000000-0000-4000-8000-000000000001"
DEFAULT_ACCOUNT_ID = f"{DEFAULT_PROFILE}:local"
STANDARD_FOLDERS = (
    ("INBOX", "Inbox", ["inbox"], 0),
    ("Drafts", "Drafts", ["drafts"], 1),
    ("Sent", "Sent", ["sent"], 2),
    ("Archive", "Archive", ["archives"], 3),
    ("Trash", "Trash", ["trash"], 4),
)


def _account(value: str) -> str:
    profile, separator, native = (value or "").partition(":")
    if (
        not separator
        or str(uuid.UUID(profile)) != profile
        or not 1 <= len(native) <= 64
        or not all(ch.isascii() and (ch.isalnum() or ch in "_-") for ch in native)
    ):
        raise ValueError("use a Yu Mail account id returned by email.accounts")
    return value


def encode_message_id(account: str, folder: str, rfc_message_id: str) -> str:
    raw = json.dumps([account, folder, rfc_message_id], separators=(",", ":")).encode("utf-8")
    return base64.urlsafe_b64encode(raw).decode("ascii").rstrip("=")


def decode_message_id(value: str) -> tuple[str, str, str]:
    if not isinstance(value, str) or not 1 <= len(value) <= 8192:
        raise ValueError("invalid Yu Mail message reference")
    try:
        raw = base64.b64decode(value + "=" * (-len(value) % 4), altchars=b"-_", validate=True)
        parts = json.loads(raw)
    except Exception as error:
        raise ValueError("invalid Yu Mail message reference") from error
    if (
        not isinstance(parts, list)
        or len(parts) != 3
        or any(not isinstance(part, str) or not 1 <= len(part) <= 4096 for part in parts)
    ):
        raise ValueError("invalid Yu Mail message reference")
    return _account(parts[0]), parts[1], parts[2]


def _message_account(value: str) -> str:
    return decode_message_id(value)[0]


def _reference(kind: str, value: str) -> str:
    return format_reference({"app_id": "email", "object_type": kind, "object_id": value})


def _private_directory(name: str) -> str:
    root = os.environ.get("YUOS_DATA_DIR")
    if not root or not os.path.isabs(root):
        raise ValueError("Mail storage requires the authenticated App data partition")
    os.makedirs(root, mode=0o700, exist_ok=True)
    directory = os.path.join(root, name)
    try:
        os.mkdir(directory, 0o700)
        _fsync_dir(root, strict=_IS_POSIX)
    except FileExistsError:
        pass
    metadata = os.stat(directory, follow_symlinks=False)
    if not stat.S_ISDIR(metadata.st_mode):
        raise ValueError("Mail storage must be a directory")
    if _IS_POSIX and (metadata.st_uid != os.geteuid() or metadata.st_mode & 0o077):
        raise ValueError("Mail storage must be a private owner-owned directory")
    return directory


def _read_record(path: str, limit: int = 65536):
    try:
        descriptor = os.open(path, os.O_RDONLY | _O_NOFOLLOW)
    except FileNotFoundError:
        return None
    with os.fdopen(descriptor, "rb") as source:
        metadata = os.fstat(source.fileno())
        if not stat.S_ISREG(metadata.st_mode):
            raise ValueError("Mail storage record must be a regular file")
        if _IS_POSIX and (
            metadata.st_nlink != 1 or metadata.st_uid != os.geteuid() or metadata.st_mode & 0o077
        ):
            raise ValueError("Mail storage record must be a private regular file")
        encoded = source.read(limit + 1)
    if len(encoded) > limit:
        raise ValueError("Mail storage record exceeds its bound")
    return json.loads(encoded)


def _lock(path: str) -> int:
    descriptor = os.open(path, os.O_CREAT | os.O_RDWR | _O_NOFOLLOW, 0o600)
    metadata = os.fstat(descriptor)
    if not stat.S_ISREG(metadata.st_mode) or (
        _IS_POSIX
        and (metadata.st_nlink != 1 or metadata.st_uid != os.geteuid() or metadata.st_mode & 0o077)
    ):
        os.close(descriptor)
        raise ValueError("Mail storage lock must be a private regular file")
    fcntl.flock(descriptor, fcntl.LOCK_EX)
    return descriptor


def _init_tables(conn: sqlite3.Connection) -> None:
    conn.executescript(
        """
        CREATE TABLE IF NOT EXISTS accounts (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            email TEXT NOT NULL,
            backend TEXT NOT NULL DEFAULT 'local',
            imap_endpoint TEXT NOT NULL DEFAULT '',
            smtp_endpoint TEXT NOT NULL DEFAULT '',
            username TEXT NOT NULL DEFAULT '',
            password TEXT NOT NULL DEFAULT '',
            can_send INTEGER NOT NULL DEFAULT 1,
            is_default INTEGER NOT NULL DEFAULT 0,
            created_ms INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS folders (
            account_id TEXT NOT NULL,
            id TEXT NOT NULL,
            name TEXT NOT NULL,
            special_use TEXT NOT NULL,
            sort_order INTEGER NOT NULL,
            PRIMARY KEY (account_id, id)
        );
        CREATE TABLE IF NOT EXISTS messages (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id TEXT NOT NULL,
            folder_id TEXT NOT NULL,
            rfc_message_id TEXT NOT NULL,
            sender TEXT NOT NULL,
            recipients TEXT NOT NULL,
            cc TEXT NOT NULL DEFAULT '',
            bcc TEXT NOT NULL DEFAULT '',
            subject TEXT NOT NULL,
            body TEXT NOT NULL,
            html TEXT NOT NULL DEFAULT '',
            snippet TEXT NOT NULL,
            date_iso TEXT NOT NULL,
            date_ms INTEGER NOT NULL,
            unread INTEGER NOT NULL DEFAULT 1,
            UNIQUE (account_id, folder_id, rfc_message_id)
        );
        CREATE TABLE IF NOT EXISTS attachments (
            account_id TEXT NOT NULL,
            folder_id TEXT NOT NULL,
            rfc_message_id TEXT NOT NULL,
            part_id TEXT NOT NULL,
            name TEXT NOT NULL,
            content_type TEXT NOT NULL,
            size INTEGER NOT NULL,
            sha256 TEXT NOT NULL,
            content BLOB NOT NULL,
            PRIMARY KEY (account_id, folder_id, rfc_message_id, part_id)
        );
        """
    )


def _seed_standard_folders(conn: sqlite3.Connection, account_id: str) -> None:
    for folder_id, folder_name, special_use, order in STANDARD_FOLDERS:
        conn.execute(
            """
            INSERT OR IGNORE INTO folders (account_id, id, name, special_use, sort_order)
            VALUES (?, ?, ?, ?, ?)
            """,
            (account_id, folder_id, folder_name, json.dumps(special_use), order),
        )


def _ensure_default_account(conn: sqlite3.Connection) -> None:
    count = conn.execute("SELECT COUNT(*) FROM accounts").fetchone()[0]
    if count == 0:
        now_ms = int(time.time() * 1000)
        conn.execute(
            """
            INSERT INTO accounts (id, name, email, backend, can_send, is_default, created_ms)
            VALUES (?, ?, ?, 'local', 1, 1, ?)
            """,
            (DEFAULT_ACCOUNT_ID, "Local Mailbox", "local@yuos.local", now_ms),
        )
        _seed_standard_folders(conn, DEFAULT_ACCOUNT_ID)


@contextmanager
def _mailbox_rw():
    pass
    pass
    directory = _private_directory("mail")
    db_path = os.path.join(directory, "mailbox.db")
    lock_fd = _lock(db_path + ".lock")
    try:
        creating = not os.path.exists(db_path)
        conn = sqlite3.connect(db_path)
        conn.row_factory = sqlite3.Row
        if creating and _IS_POSIX:
            os.chmod(db_path, 0o600)
        try:
            _init_tables(conn)
            _ensure_default_account(conn)
            yield conn
            conn.commit()
        finally:
            conn.close()
    finally:
        os.close(lock_fd)


@contextmanager
def _mailbox_ro():
    pass
    directory = _private_directory("mail")
    db_path = os.path.join(directory, "mailbox.db")
    if not os.path.exists(db_path):
        conn = sqlite3.connect(":memory:")
        conn.row_factory = sqlite3.Row
        try:
            _init_tables(conn)
            _ensure_default_account(conn)
            yield conn
        finally:
            conn.close()
        return
    conn = sqlite3.connect(f"file:{Path(db_path).as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        yield conn
    finally:
        conn.close()


def _account_row_or_raise(conn: sqlite3.Connection, account_id: str) -> dict:
    row = conn.execute("SELECT * FROM accounts WHERE id = ?", (account_id,)).fetchone()
    if row is None:
        raise ValueError(f"unknown Yu Mail account: {account_id}")
    return dict(row)


def _public_account(row: sqlite3.Row | dict) -> dict:
    item = dict(row)
    return {
        "id": item["id"],
        "name": item["name"],
        "email": item["email"],
        "backend": item["backend"],
        "imap_endpoint": item["imap_endpoint"],
        "smtp_endpoint": item["smtp_endpoint"],
        "can_send": bool(item["can_send"]),
        "default": bool(item["is_default"]),
    }


def _address_list(raw: str) -> list[str]:
    if not raw or not raw.strip():
        return []
    parsed = [
        f"{name} <{addr}>".strip() if name else addr
        for name, addr in getaddresses([raw])
        if addr
    ]
    return parsed or [part.strip() for part in raw.split(",") if part.strip()]


def _attachments_for(
    conn: sqlite3.Connection, account_id: str, folder_id: str, rfc_id: str
) -> list[dict]:
    rows = conn.execute(
        """
        SELECT part_id, name, content_type, size, sha256
        FROM attachments
        WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
        ORDER BY part_id
        """,
        (account_id, folder_id, rfc_id),
    ).fetchall()
    return [
        {
            "id": row["part_id"],
            "name": row["name"],
            "content_type": row["content_type"],
            "size": row["size"],
            "sha256": f"sha256:{row['sha256']}",
        }
        for row in rows
    ]


def _format_message(conn: sqlite3.Connection, row: sqlite3.Row | dict, *, full: bool = False) -> dict:
    item = dict(row)
    msg_id = encode_message_id(item["account_id"], item["folder_id"], item["rfc_message_id"])
    atts = _attachments_for(conn, item["account_id"], item["folder_id"], item["rfc_message_id"])
    payload: dict = {
        "id": msg_id,
        "account": item["account_id"],
        "folder": item["folder_id"],
        "rfc_message_id": item["rfc_message_id"],
        "sequence": item["seq"],
        "from": item["sender"],
        "to": _address_list(item["recipients"]),
        "cc": _address_list(item["cc"]),
        "subject": item["subject"],
        "snippet": item["snippet"],
        "date": item["date_iso"],
        "unread": bool(item["unread"]),
        "has_attachments": bool(atts),
        "attachment_count": len(atts),
        "object": _reference("mail-message", msg_id),
    }
    if full:
        body = item["body"]
        truncated = len(body.encode("utf-8")) > MAX_BODY_BYTES
        if truncated:
            body = body.encode("utf-8")[:MAX_BODY_BYTES].decode("utf-8", errors="ignore")
        payload.update({
            "bcc": _address_list(item["bcc"]),
            "body": body,
            "html": item["html"],
            "truncated": truncated,
            "attachments": atts,
        })
    return payload


def _draft_review_fingerprint(message: dict) -> str:
    canonical = json.dumps(
        {
            "account": message["account"],
            "from": message["from"],
            "to": message["to"],
            "cc": message["cc"],
            "bcc": message.get("bcc", []),
            "subject": message["subject"],
            "body": message.get("body", ""),
            "html": message.get("html", ""),
            "attachments": [
                {"id": att["id"], "name": att["name"], "size": att["size"], "sha256": att["sha256"]}
                for att in message.get("attachments", [])
            ],
        },
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    ).encode("utf-8")
    return "sha256:" + hashlib.sha256(canonical).hexdigest()


def store_incoming_message(
    account_id: str,
    *,
    sender: str,
    to: str,
    subject: str,
    body: str,
    cc: str = "",
    html: str = "",
    folder: str = "INBOX",
    rfc_message_id: str | None = None,
    unread: bool = True,
    attachments: list[dict] | None = None,
) -> dict:
    """Insert a message (and optional MIME attachments) into the local SQLite mailbox."""
    _account(account_id)
    now = datetime.now(timezone.utc)
    msg_id = rfc_message_id or make_msgid(domain="yuos.local")
    snippet = " ".join((body or "").split())[:200]
    with _mailbox_rw() as conn:
        if conn.execute("SELECT 1 FROM accounts WHERE id = ?", (account_id,)).fetchone() is None:
            local_slug = account_id.partition(":")[2]
            conn.execute(
                """
                INSERT INTO accounts (id, name, email, backend, can_send, is_default, created_ms)
                VALUES (?, ?, ?, 'local', 1, 0, ?)
                """,
                (account_id, local_slug, f"{local_slug}@yuos.local", int(now.timestamp() * 1000)),
            )
            _seed_standard_folders(conn, account_id)
        _seed_standard_folders(conn, account_id)
        conn.execute(
            """
            INSERT OR REPLACE INTO messages (
                account_id, folder_id, rfc_message_id, sender, recipients, cc, bcc,
                subject, body, html, snippet, date_iso, date_ms, unread
            ) VALUES (?, ?, ?, ?, ?, ?, '', ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                account_id,
                folder,
                msg_id,
                sender,
                to,
                cc,
                subject,
                body,
                html,
                snippet,
                now.isoformat().replace("+00:00", "Z"),
                int(now.timestamp() * 1000),
                1 if unread else 0,
            ),
        )
        conn.execute(
            "DELETE FROM attachments WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (account_id, folder, msg_id),
        )
        for index, att in enumerate(attachments or [], start=1):
            raw_bytes = att.get("content") or b""
            if isinstance(raw_bytes, str):
                raw_bytes = raw_bytes.encode("utf-8")
            part_id = str(att.get("part_id") or f"1.{index}")
            digest = hashlib.sha256(raw_bytes).hexdigest()
            conn.execute(
                """
                INSERT INTO attachments (
                    account_id, folder_id, rfc_message_id, part_id, name, content_type, size, sha256, content
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    account_id,
                    folder,
                    msg_id,
                    part_id,
                    str(att.get("name") or f"attachment-{index}.bin"),
                    str(att.get("content_type") or "application/octet-stream"),
                    len(raw_bytes),
                    digest,
                    raw_bytes,
                ),
            )
        row = conn.execute(
            "SELECT * FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (account_id, folder, msg_id),
        ).fetchone()
        return _format_message(conn, row, full=True)


def _insert_message_in_tx(
    conn: sqlite3.Connection,
    *,
    account_id: str,
    folder_id: str,
    rfc_message_id: str,
    sender: str,
    recipients: str,
    cc: str,
    bcc: str,
    subject: str,
    body: str,
    html: str = "",
    unread: bool = False,
    attachments: list[tuple] | None = None,
) -> sqlite3.Row:
    now = datetime.now(timezone.utc)
    snippet = " ".join((body or "").split())[:200]
    conn.execute(
        """
        INSERT OR REPLACE INTO messages (
            account_id, folder_id, rfc_message_id, sender, recipients, cc, bcc,
            subject, body, html, snippet, date_iso, date_ms, unread
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        (
            account_id,
            folder_id,
            rfc_message_id,
            sender,
            recipients,
            cc,
            bcc,
            subject,
            body,
            html,
            snippet,
            now.isoformat().replace("+00:00", "Z"),
            int(now.timestamp() * 1000),
            1 if unread else 0,
        ),
    )
    if attachments:
        for part_id, name, content_type, size, sha256, content in attachments:
            conn.execute(
                """
                INSERT OR REPLACE INTO attachments (
                    account_id, folder_id, rfc_message_id, part_id, name, content_type, size, sha256, content
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (account_id, folder_id, rfc_message_id, part_id, name, content_type, size, sha256, content),
            )
    return conn.execute(
        "SELECT * FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
        (account_id, folder_id, rfc_message_id),
    ).fetchone()


def _deliver_local_copies(
    conn: sqlite3.Connection,
    *,
    sender: str,
    to: str,
    cc: str,
    subject: str,
    body: str,
    rfc_message_id: str,
    attachments: list[tuple] | None = None,
) -> None:
    target_emails = {
        addr.strip().lower()
        for _, addr in getaddresses([to, cc or ""])
        if addr and addr.strip()
    }
    if not target_emails:
        return
    placeholders = ",".join("?" for _ in target_emails)
    local_targets = conn.execute(
        f"SELECT id FROM accounts WHERE backend = 'local' AND LOWER(email) IN ({placeholders})",
        tuple(target_emails),
    ).fetchall()
    for target in local_targets:
        _insert_message_in_tx(
            conn,
            account_id=target["id"],
            folder_id="INBOX",
            rfc_message_id=rfc_message_id,
            sender=sender,
            recipients=to,
            cc=cc,
            bcc="",
            subject=subject,
            body=body,
            unread=True,
            attachments=attachments,
        )


def _parser(command: str) -> argparse.ArgumentParser:
    return argparse.ArgumentParser(prog=f"email {command}", add_help=False)


def _account_parser(command: str) -> argparse.ArgumentParser:
    parser = _parser(command)
    parser.add_argument("--account", required=True, type=_account)
    return parser


def _headers(options) -> None:
    for value in (options.to, options.subject, options.cc or ""):
        if any(ch in value for ch in "\r\n\0") or len(value.encode("utf-8")) > 4096:
            raise ValueError("mail recipient and subject headers must be bounded and contain no newlines")
    if not options.to.strip():
        raise ValueError("mail recipient list cannot be empty")
    if "\0" in options.body or len(options.body.encode("utf-8")) > MAX_BODY_BYTES:
        raise ValueError("mail body exceeds the Yu Mail request limit")


def _slugify_account(email_addr: str) -> str:
    cleaned = re.sub(r"[^a-zA-Z0-9_-]+", "_", email_addr.strip().lower()).strip("_")
    return (cleaned or "account")[:64]


def cmd_accounts(args: list[str]) -> dict:
    parser = _parser("accounts")
    parser.add_argument("--email")
    parser.add_argument("--name")
    parser.add_argument("--backend", choices=["local", "imap", "himalaya", "gmail", "outlook"])
    parser.add_argument("--imap-endpoint")
    parser.add_argument("--smtp-endpoint")
    parser.add_argument("--username")
    parser.add_argument("--password")
    options = parser.parse_args(args)

    with _mailbox_rw() as conn:
        created = None
        if options.email is not None:
            email_addr = options.email.strip()
            if (
                not email_addr
                or "@" not in email_addr
                or any(ch in email_addr for ch in " \r\n\t\0")
                or len(email_addr) > 320
            ):
                raise ValueError("email must be a valid bounded address")
            if options.imap_endpoint:
                transport.parse_endpoint(options.imap_endpoint, 993)
            if options.smtp_endpoint:
                transport.parse_endpoint(options.smtp_endpoint, 587)
            inferred_backend = options.backend or (
                "imap" if (options.imap_endpoint or options.smtp_endpoint) else "local"
            )
            slug = _slugify_account(email_addr)
            account_id = f"{DEFAULT_PROFILE}:{slug}"
            display_name = (options.name or email_addr.split("@", 1)[0]).strip()[:128] or email_addr
            now_ms = int(time.time() * 1000)
            conn.execute(
                """
                INSERT INTO accounts (
                    id, name, email, backend, imap_endpoint, smtp_endpoint,
                    username, password, can_send, is_default, created_ms
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, 0, ?)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    email = excluded.email,
                    backend = excluded.backend,
                    imap_endpoint = excluded.imap_endpoint,
                    smtp_endpoint = excluded.smtp_endpoint,
                    username = excluded.username,
                    password = CASE WHEN excluded.password != '' THEN excluded.password ELSE accounts.password END
                """,
                (
                    account_id,
                    display_name,
                    email_addr,
                    inferred_backend,
                    (options.imap_endpoint or "").strip(),
                    (options.smtp_endpoint or "").strip(),
                    (options.username or "").strip(),
                    options.password or "",
                    now_ms,
                ),
            )
            _seed_standard_folders(conn, account_id)
            row = conn.execute("SELECT * FROM accounts WHERE id = ?", (account_id,)).fetchone()
            created = _public_account(row)

        rows = conn.execute(
            "SELECT * FROM accounts ORDER BY is_default DESC, created_ms ASC, id ASC"
        ).fetchall()
        payload = {"accounts": [_public_account(row) for row in rows], "backend": "yuos-mail"}
        if created is not None:
            payload["account"] = created
        return payload


def cmd_folders(args: list[str]) -> dict:
    options = _account_parser("folders").parse_args(args)
    with _mailbox_ro() as conn:
        account = _account_row_or_raise(conn, options.account)
        rows = conn.execute(
            """
            SELECT f.id, f.name, f.special_use,
                   COUNT(m.seq) AS total_count,
                   COALESCE(SUM(CASE WHEN m.unread != 0 THEN 1 ELSE 0 END), 0) AS unread_count
            FROM folders f
            LEFT JOIN messages m
              ON m.account_id = f.account_id AND m.folder_id = f.id
            WHERE f.account_id = ?
            GROUP BY f.account_id, f.id, f.name, f.special_use, f.sort_order
            ORDER BY f.sort_order ASC, f.id ASC
            """,
            (options.account,),
        ).fetchall()
        folders = [
            {
                "id": row["id"],
                "name": row["name"],
                "special_use": json.loads(row["special_use"]),
                "total_count": int(row["total_count"]),
                "unread_count": int(row["unread_count"]),
            }
            for row in rows
        ]
        if (account["backend"] == "imap" and account["imap_endpoint"]) or account["backend"] in (
            "gmail",
            "outlook",
        ):
            known = {item["id"] for item in folders}
            for remote in transport.fetch_remote_folders(account):
                if remote["id"] not in known:
                    folders.append({**remote, "total_count": 0, "unread_count": 0})
        return {"account": options.account, "folders": folders}


def cmd_list(args: list[str]) -> dict:
    parser = _account_parser("list")
    parser.add_argument("--folder")
    parser.add_argument("--max-results", type=int, default=10)
    parser.add_argument("--unread", action="store_true")
    options = parser.parse_args(args)
    if not 1 <= options.max_results <= 100:
        raise ValueError("max-results must be between 1 and 100")
    folder_id = (options.folder or "INBOX").strip() or "INBOX"
    with _mailbox_ro() as conn:
        _account_row_or_raise(conn, options.account)
        sql = """
            SELECT * FROM messages
            WHERE account_id = ? AND folder_id = ?
        """
        params: list[object] = [options.account, folder_id]
        if options.unread:
            sql += " AND unread != 0"
        sql += " ORDER BY date_ms DESC, seq DESC LIMIT ?"
        params.append(options.max_results)
        rows = conn.execute(sql, params).fetchall()
        return {
            "account": options.account,
            "folder": folder_id,
            "messages": [_format_message(conn, row, full=False) for row in rows],
        }


def widget_unread() -> dict:
    with _mailbox_ro() as conn:
        unread = "FROM messages WHERE folder_id = 'INBOX' AND unread != 0"
        count = conn.execute(f"SELECT COUNT(*) {unread}").fetchone()[0]
        rows = conn.execute(
            "SELECT account_id, folder_id, rfc_message_id, seq, sender, recipients, "
            "cc, subject, snippet, date_iso, unread "
            f"{unread} ORDER BY date_ms DESC, seq DESC LIMIT 8"
        ).fetchall()
        messages = [_format_message(conn, row, full=False) for row in rows]
    return {
        "title": "Unread mail",
        "detail": f"{count} unread" if count else "Inbox zero",
        "items": [
            {
                "title": (message["subject"] or "(no subject)")[:120],
                "detail": message["from"][:240],
                "link": message["object"],
            }
            for message in messages
        ],
        "actions": [{"id": "compose", "arguments": {}}],
        "refresh_seconds": 120,
    }


def cmd_search(args: list[str]) -> dict:
    parser = _account_parser("search")
    parser.add_argument("--query", required=True)
    parser.add_argument("--folder")
    parser.add_argument("--max-results", type=int, default=10)
    options = parser.parse_args(args)
    query_text = options.query.strip()
    if not query_text or len(query_text.encode("utf-8")) > 4096:
        raise ValueError("query must be bounded nonempty search text")
    if not 1 <= options.max_results <= 100:
        raise ValueError("max-results must be between 1 and 100")
    pattern = f"%{query_text.lower()}%"
    with _mailbox_ro() as conn:
        _account_row_or_raise(conn, options.account)
        sql = """
            SELECT * FROM messages
            WHERE account_id = ?
              AND (
                  LOWER(subject) LIKE ?
                  OR LOWER(sender) LIKE ?
                  OR LOWER(recipients) LIKE ?
                  OR LOWER(body) LIKE ?
              )
        """
        params: list[object] = [options.account, pattern, pattern, pattern, pattern]
        if options.folder:
            sql += " AND folder_id = ?"
            params.append(options.folder)
        sql += " ORDER BY date_ms DESC, seq DESC LIMIT ?"
        params.append(options.max_results)
        rows = conn.execute(sql, params).fetchall()
        return {
            "account": options.account,
            "query": query_text,
            "messages": [_format_message(conn, row, full=False) for row in rows],
        }


def cmd_read(args: list[str]) -> dict:
    parser = _account_parser("read")
    parser.add_argument("--id", required=True)
    options = parser.parse_args(args)
    ref_account, folder_id, rfc_id = decode_message_id(options.id)
    if ref_account != options.account:
        raise ValueError("message reference belongs to a different Yu Mail account")
    with _mailbox_ro() as conn:
        _account_row_or_raise(conn, options.account)
        row = conn.execute(
            """
            SELECT * FROM messages
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
            """,
            (options.account, folder_id, rfc_id),
        ).fetchone()
        if row is None:
            raise ValueError("message not found in the selected mailbox")
        return _format_message(conn, row, full=True)


def cmd_native_message(args: list[str]) -> dict:
    parser = _parser("native_message")
    parser.add_argument("--id", required=True)
    options = parser.parse_args(args)
    account = _message_account(options.id)
    return cmd_read([f"--account={account}", f"--id={options.id}"])


def cmd_native_draft(args: list[str]) -> dict:
    parser = _parser("native_draft")
    parser.add_argument("--id", required=True)
    options = parser.parse_args(args)
    ref_account, folder_id, rfc_id = decode_message_id(options.id)
    with _mailbox_ro() as conn:
        _account_row_or_raise(conn, ref_account)
        row = conn.execute(
            """
            SELECT * FROM messages
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
            """,
            (ref_account, folder_id, rfc_id),
        ).fetchone()
        if row is None or folder_id != "Drafts":
            raise ValueError("draft not found in Drafts")
        message = _format_message(conn, row, full=True)
        review = _draft_review_fingerprint(message)
        return {
            "account": ref_account,
            "draft": {
                "id": options.id,
                "account": ref_account,
                "review": review,
                "object": _reference("mail-draft", options.id),
                "message": message,
            },
        }


def _outgoing_parser(command: str) -> argparse.ArgumentParser:
    parser = _parser(command)
    parser.add_argument("--account", required=True, type=_account)
    parser.add_argument("--to", required=True)
    parser.add_argument("--subject", required=True)
    parser.add_argument("--body", required=True)
    parser.add_argument("--cc")
    parser.add_argument("--request-id")
    return parser


def cmd_send(args: list[str]) -> dict:
    options = _outgoing_parser("send").parse_args(args)
    _headers(options)
    with _mailbox_rw() as conn:
        account = _account_row_or_raise(conn, options.account)
        if not account["can_send"]:
            raise ValueError("selected account is not configured for sending")
        rfc_id = transport.send_remote(
            account,
            to=options.to,
            subject=options.subject,
            body=options.body,
            cc=options.cc,
        )
        sender_header = (
            f"{account['name']} <{account['email']}>"
            if account["name"] and "<" not in account["email"]
            else account["email"]
        )
        sent_row = _insert_message_in_tx(
            conn,
            account_id=options.account,
            folder_id="Sent",
            rfc_message_id=rfc_id,
            sender=sender_header,
            recipients=options.to,
            cc=options.cc or "",
            bcc="",
            subject=options.subject,
            body=options.body,
            unread=False,
        )
        _deliver_local_copies(
            conn,
            sender=sender_header,
            to=options.to,
            cc=options.cc or "",
            subject=options.subject,
            body=options.body,
            rfc_message_id=rfc_id,
        )
        sent_msg = _format_message(conn, sent_row, full=False)
        result = {
            "account": options.account,
            "sent": True,
            "id": sent_msg["id"],
            "rfc_message_id": rfc_id,
            "object": sent_msg["object"],
        }
    return result


def cmd_draft_save(args: list[str]) -> dict:
    parser = _outgoing_parser("draft_save")
    parser.add_argument("--id")
    parser.add_argument("--source-account", type=_account)
    options = parser.parse_args(args)
    _headers(options)
    if options.id:
        if not options.source_account or _message_account(options.id) != options.source_account:
            raise ValueError("draft replacement requires its explicit matching source-account")
        if options.source_account.partition(":")[0] != options.account.partition(":")[0]:
            raise ValueError("draft and sender must use the same Yu Mail profile")
    elif options.source_account:
        raise ValueError("source-account requires the stored draft id")

    with _mailbox_rw() as conn:
        account = _account_row_or_raise(conn, options.account)
        retained_bcc = ""
        retained_attachments: list[tuple] = []
        old_target: tuple[str, str, str] | None = None
        if options.id:
            src_account, src_folder, src_rfc_id = decode_message_id(options.id)
            _account_row_or_raise(conn, src_account)
            existing = conn.execute(
                """
                SELECT * FROM messages
                WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
                """,
                (src_account, src_folder, src_rfc_id),
            ).fetchone()
            if existing is None or src_folder != "Drafts":
                raise ValueError("source draft not found in Drafts")
            retained_bcc = existing["bcc"]
            att_rows = conn.execute(
                """
                SELECT part_id, name, content_type, size, sha256, content
                FROM attachments
                WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
                ORDER BY part_id
                """,
                (src_account, src_folder, src_rfc_id),
            ).fetchall()
            retained_attachments = [tuple(r) for r in att_rows]
            old_target = (src_account, src_folder, src_rfc_id)

        sender_header = (
            f"{account['name']} <{account['email']}>"
            if account["name"] and "<" not in account["email"]
            else account["email"]
        )
        new_rfc_id = make_msgid(domain="yuos.local")
        draft_row = _insert_message_in_tx(
            conn,
            account_id=options.account,
            folder_id="Drafts",
            rfc_message_id=new_rfc_id,
            sender=sender_header,
            recipients=options.to,
            cc=options.cc or "",
            bcc=retained_bcc,
            subject=options.subject,
            body=options.body,
            html="",
            unread=False,
            attachments=retained_attachments,
        )
        if old_target is not None:
            conn.execute(
                "DELETE FROM attachments WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
                old_target,
            )
            conn.execute(
                "DELETE FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
                old_target,
            )
        draft_msg = _format_message(conn, draft_row, full=True)
        review = _draft_review_fingerprint(draft_msg)
        return {
            "account": options.account,
            "draft": {
                "id": draft_msg["id"],
                "account": options.account,
                "review": review,
                "object": _reference("mail-draft", draft_msg["id"]),
                "message": draft_msg,
            },
        }


def cmd_draft_send(args: list[str]) -> dict:
    parser = _account_parser("draft_send")
    parser.add_argument("--id", required=True)
    parser.add_argument("--sender-account", required=True, type=_account)
    parser.add_argument("--review", required=True)
    parser.add_argument("--confirm", nargs="?", const=True, required=True, choices=[True])
    parser.add_argument("--request-id")
    options = parser.parse_args(args)
    ref_account, folder_id, rfc_id = decode_message_id(options.id)
    if ref_account != options.account:
        raise ValueError("draft belongs to a different mailbox account")
    if options.account.partition(":")[0] != options.sender_account.partition(":")[0]:
        raise ValueError("draft and sender must use the same Yu Mail profile")
    if options.confirm is not True:
        raise ValueError("sending a saved draft requires explicit confirmation")
    if (
        len(options.review) != 71
        or not options.review.startswith("sha256:")
        or any(ch not in "0123456789abcdef" for ch in options.review[7:])
    ):
        raise ValueError("draft send requires its current SHA-256 review fingerprint")

    with _mailbox_rw() as conn:
        _account_row_or_raise(conn, options.account)
        sender_acct = _account_row_or_raise(conn, options.sender_account)
        if not sender_acct["can_send"]:
            raise ValueError("sender-account is not configured for sending")
        draft_row = conn.execute(
            """
            SELECT * FROM messages
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
            """,
            (options.account, folder_id, rfc_id),
        ).fetchone()
        if draft_row is None or folder_id != "Drafts":
            return {"account": options.account, "error": "draft no longer exists", "conflicted": True}
        draft_msg = _format_message(conn, draft_row, full=True)
        current_review = _draft_review_fingerprint(draft_msg)
        if current_review != options.review:
            return {"account": options.account, "error": "draft changed since review", "conflicted": True}

        att_rows = conn.execute(
            """
            SELECT part_id, name, content_type, size, sha256, content
            FROM attachments
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
            ORDER BY part_id
            """,
            (options.account, folder_id, rfc_id),
        ).fetchall()
        retained_attachments = [tuple(r) for r in att_rows]

        sent_rfc_id = transport.send_remote(
            sender_acct,
            to=draft_row["recipients"],
            subject=draft_row["subject"],
            body=draft_row["body"],
            cc=draft_row["cc"] or None,
        )
        sender_header = (
            f"{sender_acct['name']} <{sender_acct['email']}>"
            if sender_acct["name"] and "<" not in sender_acct["email"]
            else sender_acct["email"]
        )
        sent_row = _insert_message_in_tx(
            conn,
            account_id=options.sender_account,
            folder_id="Sent",
            rfc_message_id=sent_rfc_id,
            sender=sender_header,
            recipients=draft_row["recipients"],
            cc=draft_row["cc"],
            bcc=draft_row["bcc"],
            subject=draft_row["subject"],
            body=draft_row["body"],
            html=draft_row["html"],
            unread=False,
            attachments=retained_attachments,
        )
        _deliver_local_copies(
            conn,
            sender=sender_header,
            to=draft_row["recipients"],
            cc=draft_row["cc"],
            subject=draft_row["subject"],
            body=draft_row["body"],
            rfc_message_id=sent_rfc_id,
            attachments=retained_attachments,
        )
        conn.execute(
            "DELETE FROM attachments WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (options.account, folder_id, rfc_id),
        )
        conn.execute(
            "DELETE FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (options.account, folder_id, rfc_id),
        )
        sent_msg = _format_message(conn, sent_row, full=False)
        result = {
            "account": options.sender_account,
            "sent": True,
            "id": sent_msg["id"],
            "draft_id": options.id,
            "draft_removed": True,
            "object": sent_msg["object"],
        }
    return result


def cmd_move(args: list[str]) -> dict:
    parser = _account_parser("move")
    parser.add_argument("--id", required=True)
    parser.add_argument("--folder", required=True)
    parser.add_argument("--mark-read", action="store_true")
    options = parser.parse_args(args)
    ref_account, src_folder, rfc_id = decode_message_id(options.id)
    if ref_account != options.account:
        raise ValueError("message reference belongs to a different Yu Mail account")
    target_folder = options.folder.strip()
    if not target_folder or len(target_folder) > 128:
        raise ValueError("folder must be a valid mailbox folder id")
    with _mailbox_rw() as conn:
        _account_row_or_raise(conn, options.account)
        if conn.execute(
            "SELECT 1 FROM folders WHERE account_id = ? AND id = ?",
            (options.account, target_folder),
        ).fetchone() is None:
            raise ValueError(f"unknown folder: {target_folder}")
        row = conn.execute(
            "SELECT * FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (options.account, src_folder, rfc_id),
        ).fetchone()
        if row is None:
            raise ValueError("message not found in the selected mailbox")
        new_unread = 0 if options.mark_read else int(row["unread"])
        if target_folder != src_folder:
            conn.execute(
                "DELETE FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
                (options.account, target_folder, rfc_id),
            )
            conn.execute(
                """
                UPDATE attachments SET folder_id = ?
                WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
                """,
                (target_folder, options.account, src_folder, rfc_id),
            )
        conn.execute(
            """
            UPDATE messages SET folder_id = ?, unread = ?
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
            """,
            (target_folder, new_unread, options.account, src_folder, rfc_id),
        )
        updated = conn.execute(
            "SELECT * FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (options.account, target_folder, rfc_id),
        ).fetchone()
        return _format_message(conn, updated, full=False)


def cmd_invite_respond(args: list[str]) -> dict:
    parser = _account_parser("invite_respond")
    parser.add_argument("--id", required=True)
    parser.add_argument("--response", required=True, choices=["accept", "tentative", "decline"])
    options = parser.parse_args(args)
    ref_account, folder_id, rfc_id = decode_message_id(options.id)
    if ref_account != options.account:
        raise ValueError("message reference belongs to a different Yu Mail account")
    with _mailbox_ro() as conn:
        account = _account_row_or_raise(conn, options.account)
        row = conn.execute(
            "SELECT sender FROM messages WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?",
            (options.account, folder_id, rfc_id),
        ).fetchone()
        if row is None:
            raise ValueError("message not found in the selected mailbox")
        part = conn.execute(
            """
            SELECT content FROM attachments
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ?
              AND (content_type = 'text/calendar' OR lower(name) LIKE '%.ics')
            ORDER BY part_id LIMIT 1
            """,
            (options.account, folder_id, rfc_id),
        ).fetchone()
    if part is None:
        raise ValueError("message has no calendar invitation")
    organizer = getaddresses([row["sender"]])[0][1]
    arguments = {
        "ics": bytes(part["content"]).decode("utf-8"),
        "response": options.response,
    }
    result = app_calls.call(
        "calendar",
        "calendar.import_invite",
        arguments,
        assertions={"source_mailbox": account["email"], "organizer": organizer},
    )
    if result.get("error"):
        raise ValueError(str(result["error"]))
    if result.get("isError") or result.get("is_error"):
        detail = result.get("structuredContent") or result.get("structured_content") or {}
        message = detail.get("error") if isinstance(detail, dict) else None
        if not message:
            message = "\n".join(
                item.get("text", "")
                for item in result.get("content", [])
                if item.get("type") == "text"
            )
        raise ValueError(
            message or "calendar.import_invite failed"
        )
    content = result.get("structuredContent") or result.get("structured_content")
    if isinstance(content, dict):
        return content
    raise ValueError("calendar.import_invite returned no structured result")


def cmd_attachment_file(args: list[str]) -> dict:
    parser = _parser("attachment_file")
    parser.add_argument("--path", required=True)
    options = parser.parse_args(args)
    path = safe_realpath(options.path)
    if not os.path.isabs(options.path) or path != options.path:
        raise ValueError("attachment file path must be absolute and canonical")
    pass
    metadata = os.stat(path, follow_symlinks=False)
    if not stat.S_ISREG(metadata.st_mode):
        raise ValueError("attachment path is not a regular file")
    return {
        "path": path,
        "size": metadata.st_size,
        "modified_ns": metadata.st_mtime_ns,
        "object": _reference("attachment-file", path),
    }


def cmd_attachment_download(args: list[str]) -> dict:
    parser = _account_parser("attachment_download")
    parser.add_argument("--id", required=True)
    parser.add_argument("--attachment", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--max-bytes", type=int, default=MAX_ATTACHMENT_BYTES)
    options = parser.parse_args(args)
    ref_account, folder_id, rfc_id = decode_message_id(options.id)
    if ref_account != options.account:
        raise ValueError("attachment message belongs to a different account")
    if not options.attachment.split(".") or any(
        not part or not part.isascii() or not part.isdigit()
        for part in options.attachment.split(".")
    ):
        raise ValueError("attachment must be its native MIME part identifier")
    if not 1 <= options.max_bytes <= MAX_ATTACHMENT_BYTES:
        raise ValueError("max-bytes must be between 1 and 16777216")
    path = safe_realpath(options.output)
    if not os.path.isabs(options.output) or path != options.output:
        raise ValueError("attachment output must be absolute and canonical")
    parent = os.path.dirname(path)
    if not parent or not os.path.isdir(parent):
        raise ValueError("attachment output parent directory must exist")
    pass
    with _mailbox_ro() as conn:
        _account_row_or_raise(conn, options.account)
        att_row = conn.execute(
            """
            SELECT content, size, sha256
            FROM attachments
            WHERE account_id = ? AND folder_id = ? AND rfc_message_id = ? AND part_id = ?
            """,
            (options.account, folder_id, rfc_id, options.attachment),
        ).fetchone()
        if att_row is None:
            raise ValueError("attachment part not found on message")
        content = bytes(att_row["content"])
        if len(content) > options.max_bytes:
            raise ValueError("attachment exceeds max-bytes")
        sha256_hex = att_row["sha256"]
    atomic_create_bytes(path, content, mode=0o600)
    return {
        "account": options.account,
        "id": options.id,
        "path": path,
        "bytes": len(content),
        "sha256": f"sha256:{sha256_hex}",
        "object": _reference("attachment-file", path),
        "source_message": _reference("mail-message", options.id),
    }


def cmd_sync(args: list[str]) -> dict:
    parser = _account_parser("sync")
    parser.add_argument("--reset", action="store_true")
    options = parser.parse_args(args)
    pass
    pass
    sync_dir = _private_directory("mail-sync")
    cursor_path = os.path.join(
        sync_dir, "cursor-" + hashlib.sha256(options.account.encode("utf-8")).hexdigest() + ".json"
    )
    lock_fd = _lock(cursor_path + ".lock")
    try:
        previous = _read_record(cursor_path, 8192)
        if previous is not None and (
            not isinstance(previous, dict)
            or set(previous) != {"account", "cursor"}
            or previous["account"] != options.account
            or type(previous["cursor"]) is not int
            or previous["cursor"] < 0
        ):
            raise ValueError("Yu Mail mailbox continuation is corrupt")

        with _mailbox_rw() as conn:
            account = _account_row_or_raise(conn, options.account)
            if account["backend"] in ("imap", "himalaya", "gmail", "outlook") and (
                account["imap_endpoint"] or account["backend"] != "imap"
            ):
                for incoming in reversed(transport.fetch_remote_messages(account, "INBOX", 50)):
                    existing = conn.execute(
                        """
                        SELECT 1 FROM messages
                        WHERE account_id = ? AND folder_id = 'INBOX' AND rfc_message_id = ?
                        """,
                        (options.account, incoming["rfc_message_id"]),
                    ).fetchone()
                    if existing is not None:
                        continue
                    att_tuples = [
                        (
                            att["part_id"],
                            att["name"],
                            att["content_type"],
                            att["size"],
                            att["sha256"],
                            att["content"],
                        )
                        for att in incoming.get("attachments", [])
                    ]
                    _insert_message_in_tx(
                        conn,
                        account_id=options.account,
                        folder_id="INBOX",
                        rfc_message_id=incoming["rfc_message_id"],
                        sender=incoming["sender"],
                        recipients=incoming["recipients"],
                        cc=incoming.get("cc", ""),
                        bcc="",
                        subject=incoming["subject"],
                        body=incoming["body"],
                        html=incoming.get("html", ""),
                        unread=bool(incoming.get("unread", True)),
                        attachments=att_tuples,
                    )

            max_seq = conn.execute(
                "SELECT COALESCE(MAX(seq), 0) FROM messages WHERE account_id = ? AND folder_id = 'INBOX'",
                (options.account,),
            ).fetchone()[0]
            baseline = previous is None or options.reset
            new_rows = (
                []
                if baseline
                else conn.execute(
                    """
                    SELECT seq, rfc_message_id FROM messages
                    WHERE account_id = ? AND folder_id = 'INBOX' AND seq > ?
                    ORDER BY seq ASC
                    """,
                    (options.account, previous["cursor"]),
                ).fetchall()
            )

        count = 0
        last_cursor = max_seq if baseline else previous["cursor"]
        for item in new_rows:
            msg_id = encode_message_id(options.account, "INBOX", item["rfc_message_id"])
            reference = _reference("mail-message", msg_id)
            key = "message-" + hashlib.sha256(
                json.dumps([options.account, int(item["seq"]), msg_id]).encode("utf-8")
            ).hexdigest()
            events.publish(
                "message.received",
                key,
                payload={"provider": "yuos-mail", "account": options.account, "object": reference},
            )
            last_cursor = int(item["seq"])
            count += 1

        atomic_write_json(
            cursor_path,
            {"account": options.account, "cursor": int(last_cursor)},
            mode=0o600,
            strict=_IS_POSIX,
        )
        return {
            "provider": "yuos-mail",
            "account": options.account,
            "initialised": baseline,
            "events_emitted": count,
            "more": False,
        }
    finally:
        os.close(lock_fd)


_DRAFT_SYSTEMS = {
    "formal": (
        "Draft a polite, professional email reply based on the user's context. "
        "Use a courteous tone, complete sentences, and a clear sign-off. "
        "Return only the email body — no preamble, no subject line."
    ),
    "casual": (
        "Draft a friendly, conversational email reply based on the user's context. "
        "Keep it warm and approachable but still clear. "
        "Return only the email body — no preamble, no subject line."
    ),
    "short": (
        "Draft a very short, to-the-point email reply based on the user's context. "
        "Aim for 2-3 sentences maximum. "
        "Return only the email body — no preamble, no subject line."
    ),
}


def cmd_draft(args: list[str]) -> dict:
    parser = _parser("draft")
    parser.add_argument("--context", required=True)
    parser.add_argument("--style", default="formal", choices=["formal", "casual", "short"])
    options = parser.parse_args(args)
    if not options.context.strip():
        raise ValueError("context must be nonempty")
    pass
    try:
        response = ai.chat(
            prompt=options.context,
            origin="trusted",
            system=_DRAFT_SYSTEMS[options.style],
            max_units=3000,
        )
    except ai.AiBudgetExceeded as error:
        return {"error": "Monthly AI budget exceeded", "detail": error.payload}
    except ai.AiSafetyViolation as error:
        return {"error": "safety violation", "detail": error.payload}
    except ai.AiDenied as error:
        return {"error": "AI call denied", "detail": error.payload}
    except ai.AiUnavailable as error:
        return {"error": f"AI unavailable: {error}"}
    except ai.AiError as error:
        return {"error": str(error)}
    return {
        "draft": response.text,
        "style": options.style,
        "model": response.model,
        "provider": response.provider,
        "usage": {
            "input_tokens": response.usage.input_tokens,
            "output_tokens": response.usage.output_tokens,
            "units": response.usage.units,
        },
        "budget": {
            "period": response.budget.period,
            "units_used": response.budget.units_used,
            "units_cap": response.budget.units_cap,
        },
        "review": {
            "safety": response.review.safety,
            "prompt_redacted": response.review.prompt_redacted,
        },
    }


def _request_guard(command: str, args: list[str], handler) -> dict:
    request_id = None
    filtered: list[str] = []
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--request-id" or token.startswith("--request-id="):
            if request_id is not None:
                raise ValueError("request-id must occur only once")
            if token == "--request-id":
                index += 1
                if index == len(args):
                    raise ValueError("request-id requires a canonical UUID")
                request_id = args[index]
            else:
                request_id = token.partition("=")[2]
        else:
            filtered.append(token)
        index += 1
    if request_id is None:
        return handler(args)
    if str(uuid.UUID(request_id)) != request_id:
        raise ValueError("request-id must be a canonical UUID")
    pass
    pass
    directory = _private_directory("mail-requests")
    fingerprint = hashlib.sha256(
        json.dumps(
            {"operation": command, "arguments": filtered},
            ensure_ascii=False,
            sort_keys=True,
            separators=(",", ":"),
        ).encode("utf-8")
    ).hexdigest()
    path = os.path.join(directory, request_id + ".json")
    descriptor = _lock(path + ".lock")
    try:
        previous = _read_record(path)
        if previous is not None:
            if not isinstance(previous, dict) or set(previous) != {"fingerprint", "state", "result"}:
                raise ValueError("Mail request record is corrupt")
            if previous["fingerprint"] != fingerprint:
                raise ValueError("request-id is already bound to a different Mail operation")
            if previous["state"] != "returned":
                return {
                    "error": "the previous Mail request outcome is unknown; inspect it before a new request",
                    "indeterminate": True,
                    "retryable": False,
                }
            return previous["result"]
        if sum(name.endswith(".json") for name in os.listdir(directory)) >= 10000:
            raise ValueError("Mail submission history reached its retained request limit")
        record = {"fingerprint": fingerprint, "state": "in_flight", "result": None}
        atomic_write_json(path, record, mode=0o600, strict=_IS_POSIX)
        result = handler(filtered)
        if isinstance(result, dict) and "error" in result and not result.get("conflicted"):
            result = {**result, "indeterminate": True, "retryable": False}
        record.update(state="returned", result=result)
        try:
            atomic_write_json(path, record, mode=0o600, strict=_IS_POSIX)
        except OSError as error:
            return {
                "error": f"Mail result recording failed; do not repeat the request: {error}",
                "indeterminate": True,
                "retryable": False,
                "result": result,
            }
        return result
    finally:
        os.close(descriptor)


def run(command: str, args: list[str]) -> dict:
    from yuos_sdk.canonical_argv import normalize_argparse_booleans

    args = normalize_argparse_booleans(
        args, bool_flags={"unread", "confirm", "reset", "mark_read"}
    )
    handlers = {
        "accounts": cmd_accounts,
        "folders": cmd_folders,
        "sync": cmd_sync,
        "native_message": cmd_native_message,
        "native_draft": cmd_native_draft,
        "send": cmd_send,
        "search": cmd_search,
        "list": cmd_list,
        "read": cmd_read,
        "draft_save": cmd_draft_save,
        "draft_send": cmd_draft_send,
        "move": cmd_move,
        "invite_respond": cmd_invite_respond,
        "attachment_file": cmd_attachment_file,
        "attachment_download": cmd_attachment_download,
        "draft": cmd_draft,
    }
    handler = handlers.get(command)
    if handler is None:
        return {"error": f"unknown command: {command}"}
    try:
        guarded_ops = {"send", "draft_save", "draft_send"}
        result = _request_guard(command, args, handler) if command in guarded_ops else handler(args)
        if command != "draft" and isinstance(result, dict):
            result = {**result, "provider": "yuos-mail"}
        kinds = {
            "send": "message.sent",
            "draft_send": "message.sent",
            "draft_save": "draft.saved",
            "move": "message.moved",
            "attachment_download": "attachment.downloaded",
        }
        if command in kinds and "error" not in result:
            reference = result.get("object") or result.get("draft", {}).get("object")
            payload = {"provider": "yuos-mail", "account": result.get("account"), "object": reference}
            request_key = next(
                (token.partition("=")[2] for token in args if token.startswith("--request-id=")),
                None,
            )
            if request_key is None and "--request-id" in args:
                request_key = args[args.index("--request-id") + 1]
            if request_key is None and result.get("id") is None and reference is None:
                request_key = str(uuid.uuid4())
            key = "mutation-" + hashlib.sha256(
                json.dumps(
                    {
                        "operation": command,
                        "payload": payload,
                        "id": result.get("id"),
                        "draft_id": result.get("draft_id"),
                        "request": request_key,
                    },
                    sort_keys=True,
                ).encode("utf-8")
            ).hexdigest()
            try:
                events.publish(kinds[command], key, payload=payload)
            except Exception as error:
                result = {**result, "event_error": str(error), "effects_not_repeated": True}
        return result
    except SystemExit:
        return {"error": "invalid Email arguments; use the declared Yu Mail tool schema"}
    except (ValueError, OSError, sqlite3.Error) as error:
        return {"error": str(error)}
    except RuntimeError as error:
        return {
            "error": str(error),
            "indeterminate": command in {"send", "draft_save", "draft_send"},
            "retryable": False,
        }
    except PermissionError as error:
        return {"error": str(error)}
    except kernel.KernelDenied as error:
        return {"error": str(error), "denied": True}
    except kernel.KernelUnavailable as error:
        return {
            "error": str(error),
            "indeterminate": command in {"send", "draft_save", "draft_send"},
            "retryable": False,
        }


from yuos_sdk.app import command as _sdk_command  # noqa: E402

_sdk_command("accounts")(lambda args, _op="accounts": run(_op, args))
_sdk_command("folders")(lambda args, _op="folders": run(_op, args))
_sdk_command("list")(lambda args, _op="list": run(_op, args))
_sdk_command("search")(lambda args, _op="search": run(_op, args))
_sdk_command("read")(lambda args, _op="read": run(_op, args))
_sdk_command("native_message")(lambda args, _op="native_message": run(_op, args))
_sdk_command("native_draft")(lambda args, _op="native_draft": run(_op, args))
_sdk_command("send")(lambda args, _op="send": run(_op, args))
_sdk_command("draft_save")(lambda args, _op="draft_save": run(_op, args))
_sdk_command("draft_send")(lambda args, _op="draft_send": run(_op, args))
_sdk_command("move")(lambda args, _op="move": run(_op, args))
_sdk_command("attachment_download")(lambda args, _op="attachment_download": run(_op, args))
_sdk_command("attachment_file")(lambda args, _op="attachment_file": run(_op, args))
_sdk_command("sync")(lambda args, _op="sync": run(_op, args))
_sdk_command("draft")(lambda args, _op="draft": run(_op, args))

from yuos_sdk.app import desktop as _sdk_desktop  # noqa: E402


@_sdk_desktop
def _open_desktop_gui(args=None):
    _ = args
    result = subprocess.run(
        ["gio", "launch", "/usr/share/applications/com.yuos.Mail.desktop"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return {"launched": True, "app_id": "com.yuos.Mail"}
