"""Home Assistant gateway.

Outbound-only baseline. ``send`` calls a notify service (default
``notify.notify``); ``call`` calls any HA service with arbitrary
JSON payload. Both endpoints hit
``<base>/api/services/<domain>/<service>`` with a Bearer
long-lived access token.

Common notification flows::

    yu app gateway-homeassistant send notify.mobile_app_pixel "deploy ok"
    yu app gateway-homeassistant send notify "deploy ok"   # uses notify.notify
    yu app gateway-homeassistant call light.turn_on '{"entity_id":"light.kitchen"}'

Credentials needed:

  * ``homeassistant_url``   — full base URL, e.g.
                               ``https://ha.example.com`` or
                               ``http://homeassistant.local:8123``
                               (env override: YUOS_HOMEASSISTANT_URL)
  * ``homeassistant_token`` — long-lived access token from
                               Profile → Long-Lived Access Tokens
                               (env override: YUOS_HOMEASSISTANT_TOKEN)

Stdlib only.
"""

from __future__ import annotations

import json
import os
import sys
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



PLATFORM = "homeassistant"
USER_AGENT = "YuOSHomeAssistant/0.1.0"


def _load_credential(name: str) -> tuple[str | None, str | None]:
    return credentials.load_credential(name)


def _env_or_credential(env_var: str, cred_name: str) -> tuple[str | None, str | None]:
    val = os.environ.get(env_var)
    if val and val.strip():
        return val.strip(), None
    return _load_credential(cred_name)


def _load_config() -> tuple[dict | None, str | None]:
    base, err = _env_or_credential("YUOS_HOMEASSISTANT_URL", "homeassistant_url")
    if not base:
        return None, err or "homeassistant_url required"
    token, err = _env_or_credential(
        "YUOS_HOMEASSISTANT_TOKEN", "homeassistant_token"
    )
    if not token:
        return None, err or "homeassistant_token required"
    base = base.rstrip("/")
    if not base.startswith(("https://", "http://")):
        return None, f"homeassistant_url must be http(s) URL, got: {base!r}"
    return {"base": base, "token": token}, None


def _split_service(s: str) -> tuple[str | None, str | None, str | None]:
    """Return ``(domain, service, error)``. Accepts ``notify`` (short
    for ``notify.notify``) or ``<domain>.<service>``."""
    s = s.strip()
    if not s:
        return None, None, "service required"
    if "." not in s:
        if s == "notify":
            return "notify", "notify", None
        return None, None, (
            f"service must be domain.service, got: {s!r} "
            "(only 'notify' is auto-expanded)"
        )
    domain, _, service = s.partition(".")
    domain = domain.strip()
    service = service.strip()
    if not domain or not service:
        return None, None, f"empty domain or service in: {s!r}"
    return domain, service, None


def _post_service(domain: str, service: str, payload: dict) -> dict:
    cfg, err = _load_config()
    if not cfg:
        return {"ok": False, "error": err or "homeassistant not configured"}

    body = json.dumps(payload).encode("utf-8")
    url = f"{cfg['base']}/api/services/{domain}/{service}"
    headers = {
        "Authorization": f"Bearer {cfg['token']}",
        "Content-Type": "application/json",
        "User-Agent": USER_AGENT,
        "Accept": "application/json",
    }
    try:
        status, _, raw_resp = _http_request(
            "POST",
            url,
            headers=headers,
            body=body,
            timeout=20,
        )
        raw = raw_resp.decode("utf-8", errors="replace")
        try:
            data = json.loads(raw)
        except json.JSONDecodeError:
            data = raw
        return {
            "ok": True,
            "platform": PLATFORM,
            "service": f"{domain}.{service}",
            "status": status,
            "result": data,
        }
    except urllib.error.HTTPError as e:
        try:
            err_body = e.read().decode("utf-8", errors="replace")
        except Exception:
            err_body = str(e)
        return {
            "ok": False,
            "platform": PLATFORM,
            "service": f"{domain}.{service}",
            "error": f"HTTP {e.code}: {err_body}",
        }
    except urllib.error.URLError as e:
        return {
            "ok": False,
            "platform": PLATFORM,
            "service": f"{domain}.{service}",
            "error": f"URL error: {e.reason}",
        }
    except Exception as e:
        denial = getattr(e, "denial", None)
        if denial is not None:
            return {
                "ok": False,
                "platform": PLATFORM,
                "service": f"{domain}.{service}",
                "error": "permission denied",
                "denial": denial,
            }
        raise


def _send(service: str, text: str, title: str | None) -> dict:
    if not text or not str(text).strip():
        return {"ok": False, "error": "text required"}
    domain, svc, err = _split_service(service)
    if err or not domain or not svc:
        return {"ok": False, "error": err or "invalid service"}
    if domain != "notify":
        return {
            "ok": False,
            "error": (
                f"send is for notify.* services only; got '{domain}.{svc}'. "
                "Use 'call' for other domains."
            ),
        }
    payload: dict = {"message": str(text)}
    if title and str(title).strip():
        payload["title"] = str(title).strip()
    return _post_service(domain, svc, payload)


def _call(service: str, raw_json: str) -> dict:
    domain, svc, err = _split_service(service)
    if err or not domain or not svc:
        return {"ok": False, "error": err or "invalid service"}
    if not raw_json or not str(raw_json).strip():
        return {"ok": False, "error": "json payload required"}
    try:
        payload = json.loads(raw_json)
    except json.JSONDecodeError as e:
        return {"ok": False, "error": f"json payload invalid: {e}"}
    if not isinstance(payload, dict):
        return {"ok": False, "error": "json payload must be an object"}
    return _post_service(domain, svc, payload)


def _status() -> dict:
    cfg, err = _load_config()
    return {
        "ok": True,
        "platform": PLATFORM,
        "running": False,
        "configured": cfg is not None,
        "base": cfg["base"] if cfg else None,
        "config_error": err,
        "note": "Outbound-only via HA REST /api/services/<domain>/<service>.",
    }


def run(command: str, args):
    if isinstance(args, list) and command in ("send", "call"):
        args, error = _parse_gateway_args(
            args,
            positional=("service", "text") if command == "send" else ("service", "json"),
            value_flags=("title",) if command == "send" else (),
        )
        if error:
            return {"ok": False, "error": error}
    if command == "send":
        service = ""
        text = ""
        title = None
        if isinstance(args, dict):
            service = str(args.get("service") or "")
            text = str(args.get("text", "") or "")
            t = args.get("title")
            title = str(t) if t is not None else None
        else:
            return {"ok": False, "error": "invalid args"}
        result = _send(service, text, title)
        _remember_send(PLATFORM, result, channel_id=service, text=text)
        return result
    if command == "call":
        service = ""
        raw = ""
        if isinstance(args, dict):
            service = str(args.get("service") or "")
            raw_payload = args.get("json")
            if isinstance(raw_payload, str):
                raw = raw_payload
            elif raw_payload is not None:
                raw = json.dumps(raw_payload)
        else:
            return {"ok": False, "error": "invalid args"}
        return _call(service, raw)
    if command == "status":
        return _status()
    return {"ok": False, "error": f"unknown command: {command}"}


from yuos_sdk.app import command as _sdk_command  # noqa: E402
_sdk_command("send")(lambda args, _op="send": run(_op, args))
_sdk_command("status")(lambda args, _op="status": run(_op, args))
_sdk_command("call")(lambda args, _op="call": run(_op, args))

if __name__ == "__main__":
    cmd = os.environ.get("YUOS_COMMAND") or (sys.argv[1] if len(sys.argv) > 1 else "")
    raw_args = os.environ.get("YUOS_ARGS_JSON")
    if raw_args:
        parsed_args = json.loads(raw_args)
    else:
        parsed_args = sys.argv[2:]
    print(json.dumps(run(cmd, parsed_args)))
