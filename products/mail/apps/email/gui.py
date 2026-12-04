"""Desktop window host for the Email Web UI."""

from __future__ import annotations

from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import hmac
import json
import mimetypes
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import tempfile
import threading
from typing import Any
from urllib.parse import parse_qs, unquote, urlparse

_HERE = Path(__file__).resolve().parent
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from yuos_sdk.mcp import _operation_argv  # noqa: E402
import ai_helpers  # noqa: E402

PROTOCOL = "yuos.web-app/v1"
MAX_CALL_BYTES = 2 * 1024 * 1024
AI_TOOLS = ("summarize", "smart_reply", "smart_compose", "translate", "triage", "chat")

_BROWSER_CANDIDATES = (
    "/opt/helium/helium",
    "/usr/bin/helium",
    "/usr/bin/chromium",
    "/usr/bin/google-chrome",
)


def _find_browser() -> str:
    for candidate in _BROWSER_CANDIDATES:
        if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    for name in ("helium", "chromium", "google-chrome"):
        found = shutil.which(name)
        if found:
            return found
    raise RuntimeError("No supported browser runtime found to host the Email window")


def _resolve_web_roots() -> tuple[Path, Path]:
    installed_web = _HERE / "web"
    if (installed_web / "index.html").is_file():
        return installed_web.resolve(), (installed_web / "shared").resolve()
    dev_web = _HERE.parents[1] / "web"
    dev_shared = _HERE.parents[3] / "shared" / "web"
    if (dev_web / "index.html").is_file():
        return dev_web.resolve(), dev_shared.resolve()
    raise FileNotFoundError(f"Email Web UI not found next to {_HERE}")


def _current_theme() -> str:
    home = os.environ.get("YUOS_OWNER_HOME") or os.environ.get("HOME") or ""
    if home:
        mode_file = Path(home) / ".config/cosmic/com.yuos.Theme.Mode/v1/is_dark"
        try:
            if mode_file.read_text(encoding="utf-8").strip().lower() == "true":
                return "dark"
        except OSError:
            pass
    return "light"


def _wrap_mcp_result(value: Any) -> dict[str, Any]:
    if isinstance(value, dict) and ("error" in value or value.get("ok") is False):
        text = value.get("error")
        if not isinstance(text, str) or not text:
            text = json.dumps(value, ensure_ascii=False)
        return {
            "isError": True,
            "structuredContent": value,
            "content": [{"type": "text", "text": text}],
        }
    return {
        "isError": False,
        "structuredContent": value,
        "content": [{"type": "text", "text": json.dumps(value, ensure_ascii=False)}],
    }


def _load_manifest() -> dict[str, Any]:
    manifest_path = Path(os.environ.get("YUOS_APP_MANIFEST") or (_HERE / "app.json"))
    return json.loads(manifest_path.read_text(encoding="utf-8"))


def _build_app_descriptor(manifest: dict[str, Any]) -> dict[str, Any]:
    tools = [
        {"name": tool["name"], "command": tool["name"].split(".")[-1]}
        for tool in manifest.get("mcp", {}).get("tools", [])
    ]
    return {
        "id": manifest.get("id", "email"),
        "name": "Email",
        "version": manifest.get("version", "0.3.0"),
        "protocol": PROTOCOL,
        "tools": tools,
    }


def _dispatch_tool(
    manifest: dict[str, Any],
    tool_name: str,
    arguments: dict[str, Any],
    run_fn: Any = None,
) -> dict[str, Any]:
    if run_fn is None:
        import main as mail_main

        run_fn = mail_main.run

    operations = manifest.get("operations", {})
    if tool_name.startswith("email."):
        short = tool_name[len("email.") :]
    else:
        short = tool_name

    if short in operations:
        argv = _operation_argv(operations[short], arguments)
        return _wrap_mcp_result(run_fn(short, argv))

    if short in AI_TOOLS:
        fn = getattr(ai_helpers, short)
        return _wrap_mcp_result(fn(**arguments))

    raise ValueError(f"Unknown Email tool: {tool_name}")


def _host_html(nonce: str, app_descriptor: dict[str, Any], theme: str) -> bytes:
    bg = "#141820" if theme == "dark" else "#eef0f3"
    init_json = json.dumps(
        {
            "protocol": PROTOCOL,
            "nonce": nonce,
            "app": app_descriptor,
            "theme": theme,
        },
        ensure_ascii=False,
    ).replace("</", "<\\/")
    html = f"""<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Email</title>
  <style>
    html, body {{ margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: {bg}; }}
    iframe {{ position: fixed; inset: 0; width: 100%; height: 100%; border: 0; }}
  </style>
</head>
<body>
  <iframe id="app-frame" title="Email" src="/web/index.html"
    sandbox="allow-scripts allow-forms allow-modals" referrerpolicy="no-referrer"></iframe>
  <script>
    (function () {{
      "use strict";
      const cfg = {init_json};
      const frame = document.getElementById("app-frame");
      const sendInit = () => {{
        if (!frame.contentWindow) return;
        frame.contentWindow.postMessage({{
          protocol: cfg.protocol,
          type: "init",
          nonce: cfg.nonce,
          app: cfg.app,
          theme: cfg.theme,
        }}, "*");
      }};
      frame.addEventListener("load", sendInit);
      window.addEventListener("message", async (event) => {{
        if (event.source !== frame.contentWindow || event.origin !== "null") return;
        const data = event.data;
        if (!data || data.protocol !== cfg.protocol) return;
        if (data.type === "ready") {{
          sendInit();
          return;
        }}
        if (data.type !== "call" || data.nonce !== cfg.nonce || typeof data.id !== "string") return;
        try {{
          const resp = await fetch("/api/call", {{
            method: "POST",
            headers: {{
              "Content-Type": "application/json",
              "X-YuOS-Nonce": cfg.nonce,
            }},
            body: JSON.stringify({{
              tool: data.tool,
              arguments: data.arguments || {{}},
            }}),
          }});
          const payload = await resp.json();
          frame.contentWindow.postMessage({{
            protocol: cfg.protocol,
            type: "result",
            nonce: cfg.nonce,
            id: data.id,
            ok: Boolean(payload.ok),
            result: payload.result,
            error: payload.error,
          }}, "*");
        }} catch (err) {{
          frame.contentWindow.postMessage({{
            protocol: cfg.protocol,
            type: "result",
            nonce: cfg.nonce,
            id: data.id,
            ok: false,
            error: err instanceof Error ? err.message : "Email call failed",
          }}, "*");
        }}
      }});
    }}());
  </script>
</body>
</html>
"""
    return html.encode("utf-8")


def _make_handler(
    *,
    nonce: str,
    manifest: dict[str, Any],
    app_descriptor: dict[str, Any],
    web_root: Path,
    shared_root: Path,
    run_fn: Any = None,
):
    allowed_tools = {t["name"] for t in app_descriptor["tools"]}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
            return

        def _send(self, status: int, body: bytes, content_type: str) -> None:
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self) -> None:  # noqa: N802
            parsed = urlparse(self.path)
            if parsed.path in ("/", "/email", "/email/"):
                tokens = parse_qs(parsed.query).get("token", [])
                if not tokens or not hmac.compare_digest(tokens[0], nonce):
                    self._send(HTTPStatus.FORBIDDEN, b"Forbidden", "text/plain; charset=utf-8")
                    return
                body = _host_html(nonce, app_descriptor, _current_theme())
                self._send(HTTPStatus.OK, body, "text/html; charset=utf-8")
                return

            if parsed.path.startswith("/web/"):
                rel = unquote(parsed.path[len("/web/") :]).lstrip("/")
                if rel.startswith("shared/"):
                    base = shared_root
                    sub = rel[len("shared/") :]
                else:
                    base = web_root
                    sub = rel
                try:
                    target = (base / sub).resolve()
                    target.relative_to(base)
                except (OSError, ValueError):
                    self._send(HTTPStatus.NOT_FOUND, b"Not found", "text/plain; charset=utf-8")
                    return
                if not target.is_file():
                    self._send(HTTPStatus.NOT_FOUND, b"Not found", "text/plain; charset=utf-8")
                    return
                mime, _ = mimetypes.guess_type(target.name)
                content_type = mime or "application/octet-stream"
                if content_type.startswith("text/") or content_type == "application/javascript":
                    content_type = f"{content_type}; charset=utf-8"
                self._send(HTTPStatus.OK, target.read_bytes(), content_type)
                return

            self._send(HTTPStatus.NOT_FOUND, b"Not found", "text/plain; charset=utf-8")

        def do_POST(self) -> None:  # noqa: N802
            parsed = urlparse(self.path)
            if parsed.path != "/api/call":
                self._send(HTTPStatus.NOT_FOUND, b"{}", "application/json; charset=utf-8")
                return
            supplied = self.headers.get("X-YuOS-Nonce", "")
            if not hmac.compare_digest(supplied, nonce):
                self._send(
                    HTTPStatus.FORBIDDEN,
                    json.dumps({"ok": False, "error": "Invalid session nonce"}).encode("utf-8"),
                    "application/json; charset=utf-8",
                )
                return
            try:
                length = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                length = -1
            if length < 0 or length > MAX_CALL_BYTES:
                self._send(
                    HTTPStatus.BAD_REQUEST,
                    json.dumps({"ok": False, "error": "Invalid request size"}).encode("utf-8"),
                    "application/json; charset=utf-8",
                )
                return
            try:
                raw = self.rfile.read(length)
                request = json.loads(raw.decode("utf-8"))
                tool = request.get("tool")
                arguments = request.get("arguments") or {}
                if not isinstance(tool, str) or tool not in allowed_tools or not isinstance(arguments, dict):
                    raise ValueError(f"Undeclared tool: {tool}")
                result = _dispatch_tool(manifest, tool, arguments, run_fn=run_fn)
                payload = {"ok": True, "result": result}
                self._send(
                    HTTPStatus.OK,
                    json.dumps(payload, ensure_ascii=False).encode("utf-8"),
                    "application/json; charset=utf-8",
                )
            except Exception as exc:
                self._send(
                    HTTPStatus.OK,
                    json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False).encode("utf-8"),
                    "application/json; charset=utf-8",
                )

    return Handler


def launch(args: list[str] | None = None, *, run_fn: Any = None) -> dict[str, Any]:
    """Start the local Email UI host and open the standalone desktop window."""
    _ = args
    manifest = _load_manifest()
    app_descriptor = _build_app_descriptor(manifest)
    web_root, shared_root = _resolve_web_roots()
    browser = _find_browser()
    nonce = secrets.token_hex(32)

    handler_cls = _make_handler(
        nonce=nonce,
        manifest=manifest,
        app_descriptor=app_descriptor,
        web_root=web_root,
        shared_root=shared_root,
        run_fn=run_fn,
    )
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler_cls)
    server.daemon_threads = True
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, name="yuos-mail-gui", daemon=True)
    thread.start()

    try:
        with tempfile.TemporaryDirectory(prefix="yuos-mail-ui-") as profile_dir:
            cmd = [
                browser,
                f"--user-data-dir={profile_dir}",
                f"--app=http://127.0.0.1:{port}/email/?token={nonce}",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--ozone-platform-hint=auto",
                "--window-size=1160,760",
            ]
            subprocess.run(
                cmd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )
    finally:
        server.shutdown()
        server.server_close()

    return {"launched": True, "app_id": "com.yuos.Mail"}
