"""Generic outbound webhook gateway app.

POSTs an arbitrary message body to any HTTPS endpoint with optional
auth. Designed for the long tail of integrations that don't justify
a dedicated platform-specific gateway (Zapier-style triggers,
custom on-call paging, in-house Slack-incompatible chat servers,
status pages, etc.).

Auth modes (mutually exclusive — last one specified wins):

  * ``--bearer <token>``           ``Authorization: Bearer <token>``
  * ``--basic <user:pass>``        ``Authorization: Basic base64(user:pass)``
  * ``--api-key <key>``            ``X-API-Key: <key>``
  * ``--hmac-sha256 <secret>``     ``X-Signature: sha256=<hex(hmac(secret, body))>``

Body shape: by default the body is wrapped in
``{"text": "<your message>", "platform": "webhook", "ts": <unix>}``.
Pass ``--raw`` to send the message body verbatim with
``Content-Type: text/plain`` instead.

Credentials needed (any subset, or none if you pass everything on
the command line):

  * ``webhook_default_url``    — fallback target if positional arg
                                 omitted (env override:
                                 YUOS_WEBHOOK_URL)
  * ``webhook_default_secret`` — fallback HMAC secret / bearer
                                 token (env override:
                                 YUOS_WEBHOOK_SECRET)

Stdlib only. Every outbound request funnels through
:func:`urllib.request.urlopen` so the kernel
sees a ``coarse network permission`` decision
before the bytes leave the box, and so the response cannot redirect
us back to an internal IMDS endpoint.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import os
import sys
import time
import urllib.error
import urllib.request


from yuos_sdk import credentials, memory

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



PLATFORM = "webhook"
USER_AGENT = "YuOSWebhook/0.1.0"
DEFAULT_TIMEOUT = 20


def _load_credential(name: str) -> tuple[str | None, str | None]:
    return credentials.load_credential(name)


def _env_or_credential(env_var: str, cred_name: str) -> tuple[str | None, str | None]:
    val = os.environ.get(env_var)
    if val and val.strip():
        return val.strip(), None
    return _load_credential(cred_name)


def _default_url() -> tuple[str | None, str | None]:
    return _env_or_credential("YUOS_WEBHOOK_URL", "webhook_default_url")


def _default_secret() -> tuple[str | None, str | None]:
    return _env_or_credential("YUOS_WEBHOOK_SECRET", "webhook_default_secret")


def _build_body(text: str, raw: bool) -> tuple[bytes, str]:
    if raw:
        return text.encode("utf-8"), "text/plain; charset=utf-8"
    payload = {
        "text": text,
        "platform": PLATFORM,
        "ts": int(time.time()),
    }
    return json.dumps(payload).encode("utf-8"), "application/json"


def _build_headers(
    content_type: str,
    body: bytes,
    bearer: str | None,
    basic: str | None,
    api_key: str | None,
    hmac_secret: str | None,
) -> dict[str, str]:
    headers = {
        "Content-Type": content_type,
        "User-Agent": USER_AGENT,
        "Accept": "application/json, text/plain;q=0.5, */*;q=0.1",
    }
    # Auth precedence: explicit bearer > basic > api-key > hmac
    if bearer:
        headers["Authorization"] = f"Bearer {bearer}"
    elif basic:
        encoded = base64.b64encode(basic.encode("utf-8")).decode("ascii")
        headers["Authorization"] = f"Basic {encoded}"
    elif api_key:
        headers["X-API-Key"] = api_key

    if hmac_secret:
        digest = hmac.new(
            hmac_secret.encode("utf-8"),
            body,
            hashlib.sha256,
        ).hexdigest()
        headers["X-Signature"] = f"sha256={digest}"

    return headers


def _send(
    target: str,
    text: str,
    raw: bool,
    bearer: str | None,
    basic: str | None,
    api_key: str | None,
    hmac_secret: str | None,
) -> dict:
    if not text or not str(text).strip():
        return {"ok": False, "error": "text required"}
    if not target or not str(target).strip():
        url, err = _default_url()
        if not url:
            return {
                "ok": False,
                "error": err or "target URL required (positional or webhook_default_url)",
            }
        target = url

    if not target.startswith(("https://", "http://")):
        return {
            "ok": False,
            "error": f"target must be http(s) URL, got: {target!r}",
        }

    if hmac_secret is None:
        # Look up the default HMAC secret silently — if it's not
        # configured, just don't sign the body. The caller is in
        # control: if they want signing, they pass --hmac-sha256
        # explicitly OR set webhook_default_secret.
        secret, _ = _default_secret()
        hmac_secret = secret

    body, content_type = _build_body(text, raw)
    headers = _build_headers(
        content_type, body, bearer, basic, api_key, hmac_secret
    )

    try:
        status, _resp_headers, raw_resp = _http_request(
            "POST",
            target,
            headers=headers,
            body=body,
            timeout=DEFAULT_TIMEOUT,
        )
    except urllib.error.HTTPError as e:
        try:
            err_body = e.read().decode("utf-8", errors="replace")
        except Exception:
            err_body = str(e)
        return {
            "ok": False,
            "platform": PLATFORM,
            "target": target,
            "kind": "raw" if raw else "json",
            "signed": hmac_secret is not None,
            "error": f"HTTP {e.code}: {err_body}",
        }
    except urllib.error.URLError as e:
        return {
            "ok": False,
            "platform": PLATFORM,
            "target": target,
            "kind": "raw" if raw else "json",
            "error": f"URL error: {e.reason}",
        }
    except Exception as e:
        # Catches yuos_sdk.PermissionError (which is not
        # importable here without coupling to the kernel) and any
        # other unexpected denial path.
        denial = getattr(e, "denial", None)
        if denial is not None:
            return {
                "ok": False,
                "platform": PLATFORM,
                "target": target,
                "kind": "raw" if raw else "json",
                "error": "permission denied",
                "denial": denial,
            }
        raise

    raw_body = raw_resp.decode("utf-8", errors="replace")
    return {
        "ok": True,
        "platform": PLATFORM,
        "target": target,
        "status": status,
        "kind": "raw" if raw else "json",
        "signed": hmac_secret is not None,
        "body_preview": raw_body[:200],
    }


def _status() -> dict:
    url, url_err = _default_url()
    secret, _ = _default_secret()
    return {
        "ok": True,
        "platform": PLATFORM,
        "running": False,
        "default_url_configured": url is not None,
        "default_url_error": url_err,
        "default_secret_configured": secret is not None,
        "note": (
            "Outbound-only. ``send <url> <text>`` (or just ``send <text>`` "
            "if webhook_default_url is set)."
        ),
    }


def _coerce_bool(v) -> bool:
    if isinstance(v, bool):
        return v
    if isinstance(v, str):
        return v.lower() in {"1", "true", "yes", "on"}
    return bool(v)


def _parse_args_dict(args: dict) -> dict:
    return {
        "target": str(args.get("target", "") or ""),
        "text": str(args.get("text", "") or ""),
        "raw": _coerce_bool(args.get("raw", False)),
        "bearer": (args.get("bearer") or None),
        "basic": (args.get("basic") or None),
        "api_key": (args.get("api-key") or args.get("api_key") or None),
        "hmac_secret": (args.get("hmac-sha256") or args.get("hmac_sha256") or None),
    }


def _parse_args_list(args: list) -> tuple[dict | None, str | None]:
    parsed, error = _parse_gateway_args(
        args,
        positional=("text",),
        value_flags=("target", "bearer", "basic", "api-key", "hmac-sha256"),
        bool_flags=("raw",),
    )
    if error:
        return None, error
    return {
        "target": parsed["target"] or "",
        "text": parsed["text"],
        "raw": parsed["raw"],
        "bearer": parsed["bearer"],
        "basic": parsed["basic"],
        "api_key": parsed["api-key"],
        "hmac_secret": parsed["hmac-sha256"],
    }, None


def run(command: str, args):
    if command == "send":
        if isinstance(args, dict):
            parsed = _parse_args_dict(args)
        elif isinstance(args, list):
            parsed, error = _parse_args_list(args)
            if error:
                return {"ok": False, "error": error}
        else:
            return {"ok": False, "error": "invalid args"}
        try:
            result = _send(
                parsed["target"],
                parsed["text"],
                parsed["raw"],
                parsed["bearer"],
                parsed["basic"],
                parsed["api_key"],
                parsed["hmac_secret"],
            )
            _remember_send(
                PLATFORM,
                result,
                channel_id=str(parsed.get("target") or ""),
                text=str(parsed.get("text") or parsed.get("raw") or ""),
            )
            return result
        except Exception as e:  # surface PermissionDenied cleanly
            denial = getattr(e, "denial", None)
            if denial is not None:
                return {"ok": False, "platform": PLATFORM, "error": "permission denied", "denial": denial}
            raise
    if command == "status":
        return _status()
    return {"ok": False, "error": f"unknown command: {command}"}


from yuos_sdk.app import command as _sdk_command  # noqa: E402
_sdk_command("send")(lambda args, _op="send": run(_op, args))
_sdk_command("status")(lambda args, _op="status": run(_op, args))

if __name__ == "__main__":
    cmd = os.environ.get("YUOS_COMMAND") or (sys.argv[1] if len(sys.argv) > 1 else "")
    raw_args = os.environ.get("YUOS_ARGS_JSON")
    if raw_args:
        parsed_args = json.loads(raw_args)
    else:
        parsed_args = sys.argv[2:]
    print(json.dumps(run(cmd, parsed_args)))
