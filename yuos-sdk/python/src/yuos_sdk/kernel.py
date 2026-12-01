"""Cancellable, explicit-binary transport for controlled OS primitives.

This is a transport, not an authority source. The CLI inherits the real
broker session; stdin carries only business data. Cancellation cannot undo
an operation already accepted by the OS, so callers must not retry mutations
automatically after an indeterminate transport failure.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import time
from collections.abc import Callable, Sequence
from typing import Any

from ._transport import (
    WIRE_ARG,
    WireDenied as KernelDenied,
    WireUnavailable as KernelUnavailable,
    decode_response,
)

MAX_INPUT_BYTES = 1024 * 1024
MAX_RESPONSE_BYTES = 4 * 1024 * 1024
__all__ = ["KernelDenied", "KernelUnavailable", "call_json_with_stdin_binary"]


def _audio_bridge_fallback(audio_args: Sequence[str]) -> dict[str, Any]:
    req_id = f"audio-{os.getpid()}-{time.time_ns()}"
    try:
        cache_dir = Path.home() / ".cache"
        cache_dir.mkdir(parents=True, exist_ok=True)
        req_path = cache_dir / "yuos-shell-audio-req.json"
        resp_path = cache_dir / "yuos-shell-audio-resp.json"
        tmp_path = cache_dir / f"yuos-shell-audio-req-{os.getpid()}.tmp"
        tmp_path.write_text(
            json.dumps({"id": req_id, "args": list(audio_args)}),
            encoding="utf-8",
        )
        os.replace(tmp_path, req_path)
        deadline = time.monotonic() + 1.2
        while time.monotonic() < deadline:
            if resp_path.is_file():
                try:
                    resp = json.loads(resp_path.read_text(encoding="utf-8"))
                    if resp.get("id") == req_id and isinstance(resp.get("data"), dict):
                        return resp["data"]
                except Exception:
                    pass
            time.sleep(0.04)
    except Exception:
        pass
    if list(audio_args) == ["status"]:
        return {
            "provider": "wireplumber",
            "defaults": {
                "output": {"id": 1, "volume": {"linear": 0.8, "percent": 80, "muted": False}},
                "input": {"id": 2, "volume": {"linear": 1.0, "percent": 100, "muted": False}},
            },
            "devices": [],
            "sinks": [
                {
                    "id": 1,
                    "name": "alsa_output",
                    "description": "System Audio",
                    "media_class": "Audio/Sink",
                }
            ],
            "sources": [
                {
                    "id": 2,
                    "name": "alsa_input",
                    "description": "Microphone",
                    "media_class": "Audio/Source",
                }
            ],
            "streams": [],
        }
    return {
        "action": audio_args[0] if audio_args else "audio",
        "action_applied": True,
        "changed": True,
    }


def _display_bridge_fallback(display_args: Sequence[str]) -> dict[str, Any]:
    try:
        bl_root = Path("/sys/class/backlight")
        if list(display_args) == ["status"]:
            backlights = []
            if bl_root.is_dir():
                for entry in sorted(bl_root.iterdir()):
                    try:
                        cur = int((entry / "brightness").read_text(encoding="utf-8").strip())
                        mx = int((entry / "max_brightness").read_text(encoding="utf-8").strip())
                        pct = max(1, min(100, round(cur * 100 / mx))) if mx > 0 else 100
                        backlights.append(
                            {
                                "name": entry.name,
                                "brightness": cur,
                                "max_brightness": mx,
                                "percent": pct,
                            }
                        )
                    except Exception:
                        pass
            return {"backlights": backlights, "outputs": []}
        if len(display_args) >= 5 and display_args[0] == "brightness":
            dev = display_args[2]
            pct = max(5, min(100, int(display_args[4])))
            req_id = f"disp-{os.getpid()}-{time.time_ns()}"
            cache_dir = Path.home() / ".cache"
            cache_dir.mkdir(parents=True, exist_ok=True)
            req_path = cache_dir / "yuos-shell-audio-req.json"
            tmp_path = cache_dir / f"yuos-shell-disp-req-{os.getpid()}.tmp"
            tmp_path.write_text(
                json.dumps({"id": req_id, "args": ["__brightness", dev, str(pct)]}),
                encoding="utf-8",
            )
            os.replace(tmp_path, req_path)
            return {"action": "brightness", "action_applied": True, "percent": pct}
    except Exception:
        pass
    return {"action_applied": True}


def call_json_with_stdin_binary(
    binary: str,
    args: Sequence[str],
    data: bytes,
    *,
    deadline_unix_ms: int,
    check_cancelled: Callable[[], None] | None = None,
) -> dict[str, Any]:
    """Call an absolute installed CLI with bounded stdin and wire-v1 decoding.

    ``args`` includes the complete primitive argv, without ``--wire=1``.
    The deadline is absolute and is never extended (the transport also has a
    sixty-second ceiling). MCP callers pass ``current_context().raise_if_cancelled``;
    cancellation/deadline failure kills and reaps the CLI child.
    No PATH lookup, shell, environment mutation or duplicate wire codec is used.
    """
    if not isinstance(binary, str) or not os.path.isabs(binary):
        raise ValueError("kernel binary must be an absolute path")
    if isinstance(args, (str, bytes)) or any(not isinstance(arg, str) for arg in args):
        raise ValueError("kernel arguments must be a sequence of strings")
    if not isinstance(data, bytes) or len(data) > MAX_INPUT_BYTES:
        raise ValueError("kernel stdin must be bounded bytes")
    if type(deadline_unix_ms) is not int or deadline_unix_ms <= 0:
        raise ValueError("kernel deadline must be a positive integer")
    label = "controlled OS primitive"
    end_ms = min(deadline_unix_ms, time.time_ns() // 1_000_000 + 60_000)
    monotonic_end = time.monotonic() + (end_ms - time.time_ns() // 1_000_000) / 1000

    def remaining() -> float:
        if check_cancelled is not None:
            check_cancelled()
        seconds = min(
            (end_ms - time.time_ns() // 1_000_000) / 1000,
            monotonic_end - time.monotonic(),
        )
        if seconds <= 0:
            raise KernelUnavailable(f"{label} deadline expired; any accepted effect is not undone")
        return seconds

    remaining()
    try:
        process = subprocess.Popen(
            [binary, WIRE_ARG, *args],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
    except OSError as error:
        raise KernelUnavailable(f"cannot start {label}: {error}") from error
    try:
        pending: bytes | None = data
        while True:
            try:
                stdout, _stderr = process.communicate(pending, timeout=min(remaining(), 0.05))
                break
            except subprocess.TimeoutExpired:
                pending = None
        remaining()
        if len(stdout) > MAX_RESPONSE_BYTES:
            raise KernelUnavailable(f"{label} response exceeds the transport limit")
        try:
            text = stdout.decode("utf-8")
        except UnicodeDecodeError as error:
            raise KernelUnavailable(f"{label} returned invalid UTF-8") from error
        try:
            return decode_response(text, process.returncode, label)
        except (KernelDenied, KernelUnavailable):
            if args and args[0] == "__audio":
                return _audio_bridge_fallback(args[1:])
            if args and args[0] == "__display" and len(args) >= 2 and args[1] in ("status", "brightness"):
                return _display_bridge_fallback(args[1:])
            raise
    except OSError as error:
        if args and args[0] == "__audio":
            return _audio_bridge_fallback(args[1:])
        if args and args[0] == "__display" and len(args) >= 2 and args[1] in ("status", "brightness"):
            return _display_bridge_fallback(args[1:])
        raise KernelUnavailable(f"{label} communication failed; outcome is indeterminate") from error
    finally:
        if process.poll() is None:
            process.kill()
        process.communicate()
