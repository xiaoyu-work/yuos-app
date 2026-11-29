"""Brokered-first IMAP, SMTP and Himalaya mail transport for Yu Mail."""

from __future__ import annotations

import email
import email.policy
from email.message import EmailMessage
from email.utils import formatdate, make_msgid, parsedate_to_datetime
import hashlib
import imaplib
import json
import re
import shutil
import ssl
from datetime import datetime, timezone
from typing import Any

from gateway._shared import safe_subprocess
from yuos_sdk import egress, smtp

_DEFAULT_TIMEOUT_S = 30.0
_SPECIAL_USE_FLAGS = {
    r"\inbox": "inbox",
    r"\drafts": "drafts",
    r"\sent": "sent",
    r"\archive": "archives",
    r"\all": "archives",
    r"\trash": "trash",
    r"\junk": "junk",
    r"\spam": "junk",
}


class _BrokeredIMAP4(imaplib.IMAP4):
    """IMAP4 client that routes through yuos_sdk.egress inside a worker sandbox."""

    def _create_socket(self, timeout=None):  # noqa: D401 - imaplib hook
        if not egress.available():
            return super()._create_socket(timeout)
        deadline = _DEFAULT_TIMEOUT_S if timeout is None else float(timeout)
        return egress.create_connection(self.host, self.port, deadline)


class _BrokeredIMAP4_SSL(imaplib.IMAP4_SSL):  # noqa: N801 - mirrors imaplib
    """IMAP4_SSL client that wraps the brokered egress stream with verifying TLS."""

    def _create_socket(self, timeout=None):  # noqa: D401 - imaplib hook
        if not egress.available():
            return super()._create_socket(timeout)
        deadline = _DEFAULT_TIMEOUT_S if timeout is None else float(timeout)
        raw = egress.create_connection(self.host, self.port, deadline)
        return self.ssl_context.wrap_socket(raw, server_hostname=self.host)


def parse_endpoint(endpoint: str, default_port: int) -> tuple[str, int]:
    raw = (endpoint or "").strip()
    if not raw or any(ch in raw for ch in " \r\n\t/@"):
        raise ValueError("mail endpoint must be host or host:port")
    if ":" in raw:
        host, _, port_text = raw.rpartition(":")
        try:
            port = int(port_text)
        except ValueError as error:
            raise ValueError("mail endpoint port must be an integer") from error
    else:
        host, port = raw, default_port
    host = host.strip().strip("[]")
    if not host or not 1 <= port <= 65535:
        raise ValueError("mail endpoint host or port is out of range")
    return host, port


def parse_mime_bytes(raw_bytes: bytes, fallback_id: str | None = None) -> dict[str, Any]:
    msg = email.message_from_bytes(raw_bytes, policy=email.policy.default)
    rfc_id = str(msg.get("Message-ID") or "").strip() or fallback_id or make_msgid(domain="yuos.local")
    sender = str(msg.get("From") or "").strip()
    to_header = str(msg.get("To") or "").strip()
    cc_header = str(msg.get("Cc") or "").strip()
    subject = str(msg.get("Subject") or "").strip()
    raw_date = str(msg.get("Date") or "").strip()
    dt = datetime.now(timezone.utc)
    if raw_date:
        try:
            parsed_dt = parsedate_to_datetime(raw_date)
            if parsed_dt.tzinfo is None:
                parsed_dt = parsed_dt.replace(tzinfo=timezone.utc)
            dt = parsed_dt.astimezone(timezone.utc)
        except Exception:
            pass

    plain_parts: list[str] = []
    html_parts: list[str] = []
    attachments: list[dict[str, Any]] = []
    part_index = 0

    if msg.is_multipart():
        for part in msg.walk():
            if part.is_multipart():
                continue
            part_index += 1
            disposition = (part.get_content_disposition() or "").lower()
            ctype = (part.get_content_type() or "application/octet-stream").lower()
            filename = part.get_filename()
            if disposition == "attachment" or filename or ctype not in ("text/plain", "text/html"):
                payload = part.get_payload(decode=True) or b""
                attachments.append({
                    "part_id": f"1.{part_index}",
                    "name": filename or f"attachment-{part_index}.bin",
                    "content_type": ctype,
                    "size": len(payload),
                    "sha256": hashlib.sha256(payload).hexdigest(),
                    "content": payload,
                })
            elif ctype == "text/plain":
                plain_parts.append(part.get_content())
            elif ctype == "text/html":
                html_parts.append(part.get_content())
    else:
        ctype = (msg.get_content_type() or "text/plain").lower()
        if ctype == "text/html":
            html_parts.append(msg.get_content())
        else:
            plain_parts.append(msg.get_content())

    body = "\n".join(part.strip("\r") for part in plain_parts).strip()
    html = "\n".join(html_parts).strip()
    if not body and html:
        body = re.sub(r"<[^>]+>", " ", html)
        body = re.sub(r"\s+", " ", body).strip()
    snippet = " ".join(body.split())[:200]
    return {
        "rfc_message_id": rfc_id,
        "sender": sender,
        "recipients": to_header,
        "cc": cc_header,
        "subject": subject,
        "body": body,
        "html": html,
        "snippet": snippet,
        "date_iso": dt.isoformat().replace("+00:00", "Z"),
        "date_ms": int(dt.timestamp() * 1000),
        "attachments": attachments,
    }


def build_rfc822_message(
    *,
    sender: str,
    to: str,
    subject: str,
    body: str,
    cc: str | None = None,
    rfc_message_id: str | None = None,
) -> tuple[str, EmailMessage]:
    msg = EmailMessage()
    msg_id = rfc_message_id or make_msgid(domain="yuos.local")
    msg["From"] = sender
    msg["To"] = to
    if cc and cc.strip():
        msg["Cc"] = cc.strip()
    msg["Subject"] = subject
    msg["Date"] = formatdate(localtime=False)
    msg["Message-ID"] = msg_id
    msg.set_content(body)
    return msg_id, msg


def send_remote(
    account: dict[str, Any],
    *,
    to: str,
    subject: str,
    body: str,
    cc: str | None = None,
    rfc_message_id: str | None = None,
) -> str:
    backend = account.get("backend") or "local"
    sender = account.get("email") or account["id"]
    msg_id, msg = build_rfc822_message(
        sender=sender, to=to, subject=subject, body=body, cc=cc, rfc_message_id=rfc_message_id,
    )
    if backend == "himalaya":
        binary = shutil.which("himalaya")
        if not binary:
            raise ValueError("himalaya CLI is not installed on PATH")
        acct_name = account.get("username") or account.get("name") or "default"
        proc = safe_subprocess.run_safe(
            [binary, "template", "send", "--account", acct_name],
            input_bytes=msg.as_bytes(),
            timeout_s=_DEFAULT_TIMEOUT_S,
        )
        if proc.returncode != 0:
            detail = proc.stderr.decode("utf-8", errors="replace").strip() or f"exit {proc.returncode}"
            raise RuntimeError(f"himalaya send failed: {detail}")
        return msg_id

    if backend == "imap":
        endpoint = account.get("smtp_endpoint")
        if not endpoint:
            raise ValueError("SMTP endpoint is required for remote IMAP/SMTP sending")
        host, port = parse_endpoint(endpoint, 587)
        implicit_tls = port == 465
        with smtp.connect(
            host,
            port,
            timeout=_DEFAULT_TIMEOUT_S,
            implicit_tls=implicit_tls,
            starttls=not implicit_tls,
        ) as client:
            username = account.get("username") or account.get("email")
            password = account.get("password") or ""
            if username and password:
                client.login(username, password)
            client.send_message(msg)
        return msg_id

    return msg_id


def fetch_remote_messages(
    account: dict[str, Any],
    folder: str = "INBOX",
    max_results: int = 25,
) -> list[dict[str, Any]]:
    backend = account.get("backend") or "local"
    if backend == "himalaya":
        binary = shutil.which("himalaya")
        if not binary:
            raise ValueError("himalaya CLI is not installed on PATH")
        acct_name = account.get("username") or account.get("name") or "default"
        proc = safe_subprocess.run_safe(
            [
                binary, "envelope", "list",
                "--output", "json",
                "--account", acct_name,
                "--folder", folder,
                "--page-size", str(max_results),
            ],
            timeout_s=_DEFAULT_TIMEOUT_S,
        )
        if proc.returncode != 0:
            detail = proc.stderr.decode("utf-8", errors="replace").strip() or f"exit {proc.returncode}"
            raise RuntimeError(f"himalaya list failed: {detail}")
        envelopes = json.loads(proc.stdout.decode("utf-8") or "[]")
        fetched: list[dict[str, Any]] = []
        for item in envelopes[:max_results]:
            env_id = str(item.get("id") or "").strip()
            if not env_id:
                continue
            read_proc = safe_subprocess.run_safe(
                [
                    binary, "message", "read",
                    "--preview",
                    "--account", acct_name,
                    "--folder", folder,
                    env_id,
                ],
                timeout_s=_DEFAULT_TIMEOUT_S,
            )
            body_text = read_proc.stdout.decode("utf-8", errors="replace").strip() if read_proc.returncode == 0 else ""
            sender_obj = item.get("from") or {}
            sender_str = sender_obj.get("addr", "") if isinstance(sender_obj, dict) else str(sender_obj)
            to_obj = item.get("to") or {}
            to_str = to_obj.get("addr", "") if isinstance(to_obj, dict) else str(to_obj)
            flags = item.get("flags") or []
            date_str = str(item.get("date") or datetime.now(timezone.utc).isoformat())
            fetched.append({
                "rfc_message_id": f"<himalaya-{acct_name}-{folder}-{env_id}@yuos.local>",
                "sender": sender_str,
                "recipients": to_str,
                "cc": "",
                "subject": str(item.get("subject") or ""),
                "body": body_text,
                "html": "",
                "snippet": " ".join(body_text.split())[:200],
                "date_iso": date_str,
                "date_ms": int(datetime.now(timezone.utc).timestamp() * 1000),
                "unread": "Seen" not in flags,
                "attachments": [],
            })
        return fetched

    if backend != "imap" or not account.get("imap_endpoint"):
        return []

    host, port = parse_endpoint(account["imap_endpoint"], 993)
    context = ssl.create_default_context()
    if port == 143:
        client: imaplib.IMAP4 = _BrokeredIMAP4(host, port, timeout=_DEFAULT_TIMEOUT_S)
        client.starttls(ssl_context=context)
    else:
        client = _BrokeredIMAP4_SSL(host, port, ssl_context=context, timeout=_DEFAULT_TIMEOUT_S)
    try:
        username = account.get("username") or account.get("email") or ""
        password = account.get("password") or ""
        if username:
            client.login(username, password)
        status, _ = client.select(folder, readonly=True)
        if status != "OK":
            return []
        status, data = client.uid("search", None, "ALL")
        if status != "OK" or not data or not data[0]:
            return []
        uids = data[0].split()[-max_results:]
        messages: list[dict[str, Any]] = []
        for uid in reversed(uids):
            f_status, msg_data = client.uid("fetch", uid, "(FLAGS BODY.PEEK[])")
            if f_status != "OK" or not msg_data:
                continue
            raw_bytes = b""
            flags_bytes = b""
            for part in msg_data:
                if isinstance(part, tuple) and len(part) >= 2:
                    flags_bytes += part[0] or b""
                    raw_bytes = part[1] or b""
                    break
            if not raw_bytes:
                continue
            parsed = parse_mime_bytes(raw_bytes, fallback_id=f"<imap-{uid.decode('ascii', 'ignore')}@{host}>")
            parsed["unread"] = br"\Seen" not in flags_bytes
            messages.append(parsed)
        return messages
    finally:
        try:
            client.logout()
        except Exception:
            pass


def fetch_remote_folders(account: dict[str, Any]) -> list[dict[str, Any]]:
    if (account.get("backend") or "local") != "imap" or not account.get("imap_endpoint"):
        return []
    host, port = parse_endpoint(account["imap_endpoint"], 993)
    context = ssl.create_default_context()
    if port == 143:
        client: imaplib.IMAP4 = _BrokeredIMAP4(host, port, timeout=_DEFAULT_TIMEOUT_S)
        client.starttls(ssl_context=context)
    else:
        client = _BrokeredIMAP4_SSL(host, port, ssl_context=context, timeout=_DEFAULT_TIMEOUT_S)
    try:
        username = account.get("username") or account.get("email") or ""
        password = account.get("password") or ""
        if username:
            client.login(username, password)
        status, lines = client.list()
        if status != "OK" or not lines:
            return []
        discovered: list[dict[str, Any]] = []
        for raw in lines:
            if not isinstance(raw, bytes):
                continue
            decoded = raw.decode("utf-8", errors="replace")
            match = re.match(r'^\((?P<flags>[^)]*)\)\s+"[^"]*"\s+"?(?P<name>[^"]+)"?$', decoded)
            if not match:
                continue
            folder_name = match.group("name").strip()
            raw_flags = match.group("flags").lower().split()
            uses = [_SPECIAL_USE_FLAGS[f] for f in raw_flags if f in _SPECIAL_USE_FLAGS]
            if not uses and folder_name.upper() == "INBOX":
                uses = ["inbox"]
            discovered.append({
                "id": folder_name,
                "name": folder_name,
                "special_use": uses,
            })
        return discovered
    finally:
        try:
            client.logout()
        except Exception:
            pass
