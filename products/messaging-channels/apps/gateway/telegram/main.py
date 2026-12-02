"""Telegram outbound client and Root-owned channel lifecycle presentation."""

from __future__ import annotations

import json
import os
import sys
import urllib.error
import urllib.request
import urllib.parse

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


PLATFORM = "telegram"
TG_API_BASE = "https://api.telegram.org"
TG_API_HOST = "api.telegram.org"
TG_MESSAGE_LIMIT = 4096


def _yu_bin():
    return os.environ.get("YUOS_BIN", "yu")


def _load_token():
    env_token = os.environ.get("YUOS_TELEGRAM_TOKEN")
    if env_token:
        return env_token.strip()
    token, error = credentials.load_credential("telegram_bot_token", timeout=10.0, yu_bin=_yu_bin())
    if token is None:
        raise RuntimeError(error or "telegram_bot_token not in credential store; run `yu credential store telegram_bot_token <token>` first")
    return token


def _api_call(token, method, params, timeout):
    body = urllib.parse.urlencode(params).encode("utf-8")
    _, _, raw = _http_request(
        "POST", f"{TG_API_BASE}/bot{token}/{method}",
        headers={"Content-Type": "application/x-www-form-urlencoded"}, body=body, timeout=timeout,
    )
    payload = json.loads(raw.decode("utf-8"))
    if not payload.get("ok"):
        raise RuntimeError(f"telegram api error: {payload.get('description', 'unknown')}")
    return payload


def _truncate(text):
    return text if len(text) <= TG_MESSAGE_LIMIT else text[:TG_MESSAGE_LIMIT - 1] + "\u2026"


def _send(args):
    if isinstance(args, dict):
        chat_id, text = args.get("chat_id", ""), args.get("text", "")
        if isinstance(text, list):
            text = " ".join(str(part) for part in text)
    elif isinstance(args, list) and len(args) >= 2:
        chat_id, text = args[0], " ".join(str(part) for part in args[1:])
    else:
        return {"ok": False, "error": "usage: send <chat_id> <text>"}
    try:
        _api_call(_load_token(), "sendMessage", {"chat_id": chat_id, "text": _truncate(text)}, timeout=15)
    except (urllib.error.URLError, RuntimeError) as error:
        return {"ok": False, "error": str(error)}
    return {"ok": True, "platform": PLATFORM, "sent_to": chat_id, "len": len(text)}


def run(command, args):
    if command in {"start", "stop", "status", "reply"}:
        return channels.run(PLATFORM, command, args)
    from yuos_sdk.canonical_argv import normalize_canonical_argv
    if isinstance(args, list):
        args = normalize_canonical_argv(args)
    if command == "send":
        result = _send(args)
        chat_id = str(args.get("chat_id", "")) if isinstance(args, dict) else (str(args[0]) if args else "")
        text = args.get("text", "") if isinstance(args, dict) else args[1:]
        text = " ".join(str(part) for part in text) if isinstance(text, list) else str(text)
        _remember_send(PLATFORM, result, channel_id=chat_id, text=text)
        return result
    return {"error": f"unknown command: {command}"}


from yuos_sdk.app import command as _sdk_command  # noqa: E402
_sdk_command("send")(lambda args, _op="send": run(_op, args))
_sdk_command("status")(lambda args, _op="status": run(_op, args))
_sdk_command("start")(lambda args, _op="start": run(_op, args))
_sdk_command("stop")(lambda args, _op="stop": run(_op, args))
_sdk_command("reply")(lambda args, _op="reply": run(_op, args))

if __name__ == "__main__":
    cmd = os.environ.get("YUOS_COMMAND") or (sys.argv[1] if len(sys.argv) > 1 else "")
    raw_args = os.environ.get("YUOS_ARGS_JSON")
    print(json.dumps(run(cmd, json.loads(raw_args) if raw_args else sys.argv[2:])))
