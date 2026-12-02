"""Slack gateway app.

``send`` preserves the direct Web API client. Signed inbound reception,
Activity admission, lifecycle and safe replies use the Root channel service.

Credentials: ``yu credential store slack_bot_token`` (or env
``YUOS_SLACK_TOKEN``).
"""

from __future__ import annotations

import json
import os
import sys
import urllib.error
import urllib.request


from yuos_sdk import channels, credentials, memory

def _http_request(method: str, url: str, *, headers=None, body=None, timeout: float = 20.0):
    req = urllib.request.Request(url, data=body, headers=dict(headers or {}), method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.status, dict(resp.headers), resp.read()


def _remember_send(platform: str, result, *, channel_id: str = "", text: str = "") -> None:
    try:
        if not isinstance(result, dict) or not result.get("ok"):
            return
        snippet = str(text or "").strip()
        if len(snippet) > 200:
            snippet = snippet[:199] + "…"
        bits = [f"Sent via {platform}"]
        if channel_id:
            bits.append(f"to {channel_id}")
        if snippet:
            bits.append(f"— {snippet}")
        memory.remember(source=f"gateway-{platform}", text=" ".join(bits), kind="event", tags=[platform, "outbound"])
    except Exception:
        pass


def _parse_gateway_args(args, *, positional=(), value_flags=(), bool_flags=()):
    values = {name: "" for name in positional}
    values.update({name: None for name in value_flags})
    values.update({name: False for name in bool_flags})
    positionals = []
    options = True
    index = 0
    while index < len(args):
        token = str(args[index])
        if options and token == "--":
            options = False
            index += 1
            continue
        if options and token.startswith("--"):
            raw = token[2:]
            name, separator, inline = raw.partition("=")
            if name in bool_flags:
                if separator:
                    normalized = inline.strip().lower()
                    if normalized not in {"1", "true", "yes", "on", "0", "false", "no", "off"}:
                        return None, f"--{name} requires a boolean value"
                    values[name] = normalized in {"1", "true", "yes", "on"}
                else:
                    values[name] = True
                index += 1
                continue
            if name in value_flags:
                if separator:
                    values[name] = inline
                    index += 1
                    continue
                if index + 1 >= len(args) or str(args[index + 1]).startswith("--"):
                    return None, f"--{name} requires a value"
                values[name] = str(args[index + 1])
                index += 2
                continue
            return None, f"unknown flag: --{name}"
        positionals.append(token)
        index += 1
    if len(positionals) > len(positional):
        return None, f"too many positional arguments: {positionals!r}"
    for name, value in zip(positional, positionals):
        values[name] = value
    return values, None



PLATFORM = "slack"
SLACK_API = "https://slack.com/api"
USER_AGENT = "yuos-gateway-slack/0.2.0"
# Slack hard limit per chat.postMessage text field ~40k chars; keep a
# conservative cap that still covers normal agent replies cleanly.
MAX_LEN = 4000


def _load_token() -> tuple[str | None, str | None]:
    """Returns (token, error)."""
    env_tok = os.environ.get("YUOS_SLACK_TOKEN")
    if env_tok:
        return env_tok.strip(), None
    return credentials.load_credential("slack_bot_token")


def _truncate(text: str, limit: int = MAX_LEN) -> str:
    if len(text) <= limit:
        return text
    return text[: limit - 1] + "\u2026"


def _send(channel_id: str, text: str) -> dict:
    if not channel_id or not channel_id.strip():
        return {"ok": False, "error": "channel_id required"}
    if not text or not str(text).strip():
        return {"ok": False, "error": "text required"}
    token, err = _load_token()
    if not token:
        return {"ok": False, "error": err or "no token"}

    body = json.dumps({"channel": channel_id, "text": _truncate(str(text))}).encode("utf-8")
    headers = {
        "Authorization": f"Bearer {token}",
        "Content-Type": "application/json; charset=utf-8",
        "User-Agent": USER_AGENT,
    }
    try:
        _, _, raw_resp = _http_request(
            "POST",
            f"{SLACK_API}/chat.postMessage",
            headers=headers,
            body=body,
            timeout=15,
        )
        raw = raw_resp.decode("utf-8", errors="replace")
    except urllib.error.HTTPError as e:
        try:
            err_body = e.read().decode("utf-8", errors="replace")
        except Exception:
            err_body = str(e)
        return {
            "ok": False,
            "platform": PLATFORM,
            "error": f"HTTP {e.code}: {err_body}",
        }
    except urllib.error.URLError as e:
        return {"ok": False, "platform": PLATFORM, "error": f"URL error: {e.reason}"}
    except Exception as e:
        denial = getattr(e, "denial", None)
        if denial is not None:
            return {"ok": False, "platform": PLATFORM, "error": "permission denied", "denial": denial}
        raise

    try:
        data = json.loads(raw)
    except json.JSONDecodeError:
        return {"ok": False, "platform": PLATFORM, "error": f"non-JSON response: {raw}"}

    if not isinstance(data, dict) or not data.get("ok"):
        # Slack always returns 200 OK and signals errors via the JSON
        # ``ok`` field plus an ``error`` string. Surface that even on
        # HTTP success so callers don't think the post succeeded.
        return {
            "ok": False,
            "platform": PLATFORM,
            "error": data.get("error", "unknown") if isinstance(data, dict) else "unknown",
            "response": data,
        }

    return {
        "ok": True,
        "platform": PLATFORM,
        "channel_id": channel_id,
        "ts": data.get("ts"),
    }


def run(command: str, args):
    if command in {"status", "start", "stop", "reply"}:
        return channels.run(PLATFORM, command, args)
    from yuos_sdk.canonical_argv import normalize_canonical_argv
    if isinstance(args, list):
        args = normalize_canonical_argv(args)
    if command == "send":
        if isinstance(args, list):
            channel_id = args[0] if len(args) > 0 else ""
            text = args[1] if len(args) > 1 else ""
        elif isinstance(args, dict):
            channel_id = args.get("channel_id", "")
            text = args.get("text", "")
        else:
            return {"ok": False, "error": "invalid args"}
        result = _send(str(channel_id), str(text))
        _remember_send(PLATFORM, result, channel_id=str(channel_id), text=str(text))
        return result
    return {"ok": False, "error": f"unknown command: {command}"}


from yuos_sdk.app import command as _sdk_command  # noqa: E402
_sdk_command("send")(lambda args, _op="send": run(_op, args))
_sdk_command("status")(lambda args, _op="status": run(_op, args))
_sdk_command("start")(lambda args, _op="start": run(_op, args))
_sdk_command("stop")(lambda args, _op="stop": run(_op, args))
_sdk_command("reply")(lambda args, _op="reply": run(_op, args))

if __name__ == "__main__":
    cmd = os.environ.get("YUOS_COMMAND") or (sys.argv[1] if len(sys.argv) > 1 else "")
    raw_args = os.environ.get("YUOS_ARGS_JSON")
    if raw_args:
        parsed_args = json.loads(raw_args)
    else:
        parsed_args = sys.argv[2:]
    print(json.dumps(run(cmd, parsed_args)))
