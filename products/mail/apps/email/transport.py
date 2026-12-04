"""Brokered-first IMAP, SMTP and Himalaya mail transport for Yu Mail."""

from __future__ import annotations

import base64
import email
import email.policy
from email.message import EmailMessage
from email.utils import formatdate, make_msgid, parsedate_to_datetime
import hashlib
import imaplib
import json
import os
import re
import shutil
import ssl
from datetime import datetime, timezone
from typing import Any
import urllib.error
import urllib.parse
import urllib.request

import smtplib
import subprocess
from yuos_sdk.credentials import load_credential
from yuos_sdk.env_scrub import scrub_env

_DEFAULT_TIMEOUT_S = 30.0
_GMAIL_API = "https://gmail.googleapis.com/gmail/v1/users/me"
_GRAPH_API = "https://graph.microsoft.com/v1.0/me"

_OAUTH_PROVIDER_MAP = {
    "gmail": ("google", "GOOGLE_ACCESS_TOKEN"),
    "google": ("google", "GOOGLE_ACCESS_TOKEN"),
    "outlook": ("microsoft", "MICROSOFT_ACCESS_TOKEN"),
    "microsoft": ("microsoft", "MICROSOFT_ACCESS_TOKEN"),
}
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
        proc = subprocess.run(
            [binary, "template", "send", "--account", acct_name],
            input=msg.as_bytes(),
            capture_output=True,
            timeout=_DEFAULT_TIMEOUT_S,
            env=scrub_env(),
        )
        if proc.returncode != 0:
            detail = proc.stderr.decode("utf-8", errors="replace").strip() or f"exit {proc.returncode}"
            raise RuntimeError(f"himalaya send failed: {detail}")
        return msg_id

    if backend == "gmail":
        raw_b64 = base64.urlsafe_b64encode(msg.as_bytes()).decode("ascii")
        _oauth_json("gmail", "POST", f"{_GMAIL_API}/messages/send", {"raw": raw_b64})
        return msg_id

    if backend == "outlook":
        to_list = [{"emailAddress": {"address": addr.strip()}} for addr in to.split(",") if addr.strip()]
        cc_list = [
            {"emailAddress": {"address": addr.strip()}}
            for addr in (cc or "").split(",")
            if addr.strip()
        ]
        payload: dict[str, Any] = {
            "message": {
                "subject": subject,
                "body": {"contentType": "Text", "content": body},
                "toRecipients": to_list,
            },
            "saveToSentItems": True,
        }
        if cc_list:
            payload["message"]["ccRecipients"] = cc_list
        _oauth_json("outlook", "POST", f"{_GRAPH_API}/sendMail", payload)
        return msg_id

    if backend == "imap":
        endpoint = account.get("smtp_endpoint")
        if not endpoint:
            raise ValueError("SMTP endpoint is required for remote IMAP/SMTP sending")
        host, port = parse_endpoint(endpoint, 587)
        implicit_tls = port == 465
        ctx = ssl.create_default_context()
        with (
            smtplib.SMTP_SSL(host, port, timeout=_DEFAULT_TIMEOUT_S, context=ctx)
            if implicit_tls
            else smtplib.SMTP(host, port, timeout=_DEFAULT_TIMEOUT_S)
        ) as client:
            if not implicit_tls:
                client.ehlo()
                client.starttls(context=ctx)
                client.ehlo()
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
        proc = subprocess.run(
            [
                binary, "envelope", "list",
                "--output", "json",
                "--account", acct_name,
                "--folder", folder,
                "--page-size", str(max_results),
            ], input=None, capture_output=True, timeout=_DEFAULT_TIMEOUT_S, env=scrub_env())
        if proc.returncode != 0:
            detail = proc.stderr.decode("utf-8", errors="replace").strip() or f"exit {proc.returncode}"
            raise RuntimeError(f"himalaya list failed: {detail}")
        envelopes = json.loads(proc.stdout.decode("utf-8") or "[]")
        fetched: list[dict[str, Any]] = []
        for item in envelopes[:max_results]:
            env_id = str(item.get("id") or "").strip()
            if not env_id:
                continue
            read_proc = subprocess.run([
                    binary, "message", "read",
                    "--preview",
                    "--account", acct_name,
                    "--folder", folder,
                    env_id,
                ], input=None, capture_output=True, timeout=_DEFAULT_TIMEOUT_S, env=scrub_env())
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

    if backend == "gmail":
        return _gmail_fetch_messages(folder=folder, max_results=max_results)

    if backend == "outlook":
        return _outlook_fetch_messages(folder=folder, max_results=max_results)

    if backend != "imap" or not account.get("imap_endpoint"):
        return []

    host, port = parse_endpoint(account["imap_endpoint"], 993)
    context = ssl.create_default_context()
    if port == 143:
        client: imaplib.IMAP4 = imaplib.IMAP4(host, port, timeout=_DEFAULT_TIMEOUT_S)
        client.starttls(ssl_context=context)
    else:
        client = imaplib.IMAP4_SSL(host, port, ssl_context=context, timeout=_DEFAULT_TIMEOUT_S)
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
    backend = account.get("backend") or "local"
    if backend == "gmail":
        return _gmail_fetch_folders()
    if backend == "outlook":
        return _outlook_fetch_folders()
    if backend != "imap" or not account.get("imap_endpoint"):
        return []
    host, port = parse_endpoint(account["imap_endpoint"], 993)
    context = ssl.create_default_context()
    if port == 143:
        client: imaplib.IMAP4 = imaplib.IMAP4(host, port, timeout=_DEFAULT_TIMEOUT_S)
        client.starttls(ssl_context=context)
    else:
        client = imaplib.IMAP4_SSL(host, port, ssl_context=context, timeout=_DEFAULT_TIMEOUT_S)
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


def _yu_bin() -> str:
    return (
        os.environ.get("YUOS_BIN")
        or os.environ.get("YUOS_KERNEL_BIN")
        or shutil.which("yu")
        or "/usr/local/bin/yu"
    )


def _refresh_oauth_token(provider: str, namespace: str = "default") -> bool:
    result = subprocess.run(
        [_yu_bin(), "credential", "oauth-refresh", provider, "--namespace", namespace],
        check=False,
        capture_output=True,
        text=True,
        timeout=20,
        env=scrub_env(),
    )
    return result.returncode == 0


def _oauth_access_token(backend: str, *, allow_refresh: bool = True) -> str:
    provider, cred_name = _OAUTH_PROVIDER_MAP[backend]
    token, err = load_credential(cred_name, namespace="default")
    if token:
        return token
    if allow_refresh and _refresh_oauth_token(provider):
        token, err = load_credential(cred_name, namespace="default")
        if token:
            return token
    raise RuntimeError(
        f"{provider.title()} account is not signed in ({err or 'missing OAuth token'})"
    )


def oauth_status(provider: str) -> dict[str, bool]:
    norm = "google" if provider in ("google", "gmail") else "microsoft"
    token_name = "GOOGLE_ACCESS_TOKEN" if norm == "google" else "MICROSOFT_ACCESS_TOKEN"
    client_name = "GOOGLE_CLIENT_ID" if norm == "google" else "MICROSOFT_CLIENT_ID"
    token, _ = load_credential(token_name, namespace="default")
    client_id, _ = load_credential(client_name, namespace="default")
    env_client = os.environ.get(
        "YUOS_GOOGLE_OAUTH_CLIENT_ID" if norm == "google" else "YUOS_MICROSOFT_OAUTH_CLIENT_ID"
    )
    return {
        "signed_in": bool(token),
        "client_configured": bool(client_id or env_client),
    }


def store_oauth_client_config(
    provider: str,
    *,
    client_id: str,
    client_secret: str = "",
    tenant_id: str = "",
) -> None:
    norm = "google" if provider in ("google", "gmail") else "microsoft"
    items: list[tuple[str, str]] = []
    if norm == "google":
        if client_id.strip():
            items.append(("GOOGLE_CLIENT_ID", client_id.strip()))
        if client_secret.strip():
            items.append(("GOOGLE_CLIENT_SECRET", client_secret.strip()))
    else:
        if client_id.strip():
            items.append(("MICROSOFT_CLIENT_ID", client_id.strip()))
        if tenant_id.strip():
            items.append(("MICROSOFT_TENANT_ID", tenant_id.strip()))
    env = scrub_env()
    for name, value in items:
        proc = subprocess.run(
            [_yu_bin(), "credential", "store", name, "--namespace", "default", "--value", value],
            check=False,
            capture_output=True,
            text=True,
            timeout=15,
            env=env,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout or "").strip() or f"exit {proc.returncode}"
            raise RuntimeError(f"Failed to store {name}: {detail}")


def run_oauth_login(provider: str, *, on_output: Any = None) -> dict[str, Any]:
    norm = "google" if provider in ("google", "gmail") else "microsoft"
    env = scrub_env()
    # Strip App context so `yu credential oauth-login` runs as the logged-in user's CLI session.
    for key in list(env):
        if key.startswith("YUOS_APP_") or key in ("YUOS_SESSION", "YUOS_COMMAND"):
            env.pop(key, None)
    for key in ("WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "BROWSER"):
        if os.environ.get(key):
            env[key] = os.environ[key]
    proc = subprocess.Popen(
        [_yu_bin(), "credential", "oauth-login", norm, "--namespace", "default", "--timeout", "180"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=env,
    )
    stderr_lines: list[str] = []
    if proc.stderr is not None:
        for line in proc.stderr:
            stripped = line.strip()
            if stripped:
                stderr_lines.append(stripped)
                if on_output is not None:
                    on_output(stripped)
    stdout = proc.stdout.read() if proc.stdout is not None else ""
    code = proc.wait()
    if code != 0:
        detail = ""
        for raw in (stdout.strip(), "\n".join(stderr_lines)):
            if not raw:
                continue
            try:
                parsed = json.loads(raw)
                if isinstance(parsed, dict) and parsed.get("error"):
                    detail = str(parsed["error"])
                    break
            except ValueError:
                detail = raw.splitlines()[-1]
                break
        raise RuntimeError(detail or f"{norm} OAuth login failed (exit {code})")
    try:
        return json.loads(stdout) if stdout.strip() else {"authorized": True}
    except ValueError:
        return {"authorized": True}


def _oauth_json(
    backend: str,
    method: str,
    url: str,
    body: dict[str, Any] | None = None,
) -> dict[str, Any]:
    provider, _ = _OAUTH_PROVIDER_MAP[backend]
    raw_body = json.dumps(body).encode("utf-8") if body is not None else None
    last_error: Exception | None = None

    for attempt in range(2):
        token = _oauth_access_token(backend, allow_refresh=(attempt == 0))
        headers = {
            "Authorization": f"Bearer {token}",
            "Accept": "application/json",
        }
        if raw_body is not None:
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=raw_body, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=_DEFAULT_TIMEOUT_S) as resp:
                data = resp.read()
                return json.loads(data.decode("utf-8")) if data else {}
        except urllib.error.HTTPError as err:
            if err.code == 401 and attempt == 0 and _refresh_oauth_token(provider):
                continue
            detail = err.read().decode("utf-8", errors="replace").strip()[:300]
            last_error = RuntimeError(f"{backend} API HTTP {err.code}: {detail}")
            break
        except Exception as err:
            last_error = RuntimeError(f"{backend} API request failed: {err}")
            break

    raise last_error or RuntimeError(f"{backend} API request failed")


def fetch_oauth_profile(backend: str) -> tuple[str, str]:
    if backend in ("gmail", "google"):
        data = _oauth_json("gmail", "GET", f"{_GMAIL_API}/profile")
        addr = str(data.get("emailAddress") or "").strip()
        if not addr:
            raise RuntimeError("Could not read Gmail address from Google profile")
        return addr, addr.split("@", 1)[0]
    data = _oauth_json("outlook", "GET", _GRAPH_API)
    addr = str(data.get("mail") or data.get("userPrincipalName") or "").strip()
    name = str(data.get("displayName") or "").strip() or addr.split("@", 1)[0]
    if not addr:
        raise RuntimeError("Could not read email address from Microsoft profile")
    return addr, name


def _gmail_fetch_folders() -> list[dict[str, Any]]:
    data = _oauth_json("gmail", "GET", f"{_GMAIL_API}/labels")
    mapping = {
        "INBOX": ("INBOX", "Inbox", ["inbox"]),
        "DRAFT": ("Drafts", "Drafts", ["drafts"]),
        "SENT": ("Sent", "Sent", ["sent"]),
        "TRASH": ("Trash", "Trash", ["trash"]),
    }
    folders: list[dict[str, Any]] = []
    for label in data.get("labels") or []:
        lid = str(label.get("id") or "")
        if lid in mapping:
            fid, name, uses = mapping[lid]
            folders.append({"id": fid, "name": name, "special_use": uses})
        elif label.get("type") == "user" and label.get("name"):
            folders.append({"id": str(label["name"]), "name": str(label["name"]), "special_use": []})
    return folders


def _gmail_fetch_messages(folder: str = "INBOX", max_results: int = 25) -> list[dict[str, Any]]:
    label_map = {"INBOX": "INBOX", "Drafts": "DRAFT", "Sent": "SENT", "Trash": "TRASH"}
    label_id = label_map.get(folder, folder)
    qs = urllib.parse.urlencode({"labelIds": label_id, "maxResults": str(min(max_results, 25))})
    listing = _oauth_json("gmail", "GET", f"{_GMAIL_API}/messages?{qs}")
    messages: list[dict[str, Any]] = []
    for stub in (listing.get("messages") or [])[:max_results]:
        mid = str(stub.get("id") or "").strip()
        if not mid:
            continue
        detail = _oauth_json("gmail", "GET", f"{_GMAIL_API}/messages/{urllib.parse.quote(mid)}?format=raw")
        raw_b64 = str(detail.get("raw") or "")
        if not raw_b64:
            continue
        padded = raw_b64 + "=" * (-len(raw_b64) % 4)
        parsed = parse_mime_bytes(base64.urlsafe_b64decode(padded), fallback_id=f"<gmail-{mid}@gmail.com>")
        labels = detail.get("labelIds") or []
        parsed["unread"] = "UNREAD" in labels
        messages.append(parsed)
    return messages


def _outlook_fetch_folders() -> list[dict[str, Any]]:
    data = _oauth_json("outlook", "GET", f"{_GRAPH_API}/mailFolders?$top=50")
    folders: list[dict[str, Any]] = []
    special_map = {
        "inbox": ("INBOX", ["inbox"]),
        "drafts": ("Drafts", ["drafts"]),
        "sent items": ("Sent", ["sent"]),
        "archive": ("Archive", ["archives"]),
        "deleted items": ("Trash", ["trash"]),
    }
    for entry in data.get("value") or []:
        name = str(entry.get("displayName") or "").strip()
        if not name:
            continue
        fid, uses = special_map.get(name.lower(), (name, []))
        folders.append({"id": fid, "name": name, "special_use": uses})
    return folders


def _outlook_fetch_messages(folder: str = "INBOX", max_results: int = 25) -> list[dict[str, Any]]:
    folder_map = {
        "INBOX": "inbox",
        "Drafts": "drafts",
        "Sent": "sentitems",
        "Archive": "archive",
        "Trash": "deleteditems",
    }
    well_known = folder_map.get(folder, folder)
    qs = urllib.parse.urlencode({
        "$top": str(min(max_results, 25)),
        "$orderby": "receivedDateTime desc",
        "$select": "id,internetMessageId,subject,from,toRecipients,ccRecipients,receivedDateTime,isRead,bodyPreview,body",
    })
    data = _oauth_json("outlook", "GET", f"{_GRAPH_API}/mailFolders/{urllib.parse.quote(well_known)}/messages?{qs}")
    messages: list[dict[str, Any]] = []
    for item in (data.get("value") or [])[:max_results]:
        def _fmt_addr(entry: Any) -> str:
            if not isinstance(entry, dict):
                return ""
            ea = entry.get("emailAddress") or {}
            name = str(ea.get("name") or "").strip()
            addr = str(ea.get("address") or "").strip()
            return f"{name} <{addr}>" if name and addr else addr

        body_obj = item.get("body") or {}
        content_type = str(body_obj.get("contentType") or "text").lower()
        raw_content = str(body_obj.get("content") or "")
        if content_type == "html":
            plain = re.sub(r"<[^>]+>", " ", raw_content)
            plain = re.sub(r"\s+", " ", plain).strip()
            html = raw_content
        else:
            plain = raw_content.strip()
            html = ""

        received = str(item.get("receivedDateTime") or datetime.now(timezone.utc).isoformat())
        try:
            dt = datetime.fromisoformat(received.replace("Z", "+00:00")).astimezone(timezone.utc)
            date_iso = dt.isoformat().replace("+00:00", "Z")
            date_ms = int(dt.timestamp() * 1000)
        except ValueError:
            now = datetime.now(timezone.utc)
            date_iso = now.isoformat().replace("+00:00", "Z")
            date_ms = int(now.timestamp() * 1000)

        rfc_id = str(item.get("internetMessageId") or "").strip() or f"<outlook-{item.get('id', '')}@outlook.com>"
        messages.append({
            "rfc_message_id": rfc_id,
            "sender": _fmt_addr(item.get("from")),
            "recipients": ", ".join(filter(None, (_fmt_addr(r) for r in (item.get("toRecipients") or [])))),
            "cc": ", ".join(filter(None, (_fmt_addr(r) for r in (item.get("ccRecipients") or [])))),
            "subject": str(item.get("subject") or ""),
            "body": plain or str(item.get("bodyPreview") or ""),
            "html": html,
            "snippet": str(item.get("bodyPreview") or " ".join(plain.split()))[:200],
            "date_iso": date_iso,
            "date_ms": date_ms,
            "unread": not bool(item.get("isRead", False)),
            "attachments": [],
        })
    return messages

