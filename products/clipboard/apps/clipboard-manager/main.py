"""clipboard-manager — Wayland clipboard access through wl-clipboard."""

import base64
import subprocess
import tempfile

from yuos_sdk import policy


def _selection(primary: bool) -> list[str]:
    return ["--primary"] if primary else []


def _paste(*args: str) -> bytes:
    result = subprocess.run(["wl-paste", *args], capture_output=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.decode(errors="replace").strip())
    return result.stdout


def _copy(*args: str, source: str | None = None) -> None:
    # wl-copy forks a server that keeps our stdio open until the selection
    # changes, so wait for the wl-copy process only and read stderr from a file.
    with tempfile.TemporaryFile() as errors:
        with open(source or "/dev/null", "rb") as stdin:
            code = subprocess.run(
                ["wl-copy", *args],
                stdin=stdin,
                stdout=subprocess.DEVNULL,
                stderr=errors,
                check=False,
            ).returncode
        if code != 0:
            errors.seek(0)
            raise RuntimeError(errors.read().decode(errors="replace").strip())


def _types(primary: bool) -> list[str]:
    return _paste("--list-types", *_selection(primary)).decode().split()


def status(primary: bool = False) -> dict:
    policy.require("clipboard.read", name="selection")
    types = _types(primary)
    return {"selection": "primary" if primary else "clipboard", "types": types}


def list_types(primary: bool = False) -> dict:
    policy.require("clipboard.read", name="selection")
    return {"types": _types(primary)}


def read(mime: str | None = None, primary: bool = False) -> dict:
    policy.require("clipboard.read", name="selection")
    args = ["--no-newline", *_selection(primary)]
    if mime is not None:
        args.extend(["--type", mime])
    content = _paste(*args)
    try:
        return {"mime": mime, "text": content.decode()}
    except UnicodeDecodeError:
        return {"mime": mime, "base64": base64.b64encode(content).decode()}


def write(
    source: str,
    mime: str | None = None,
    primary: bool = False,
) -> dict:
    policy.require("clipboard.write", name="selection")
    policy.require("fs.read", path=source)
    args = _selection(primary)
    if mime is not None:
        args.extend(["--type", mime])
    _copy(*args, source=source)
    return {"source": source, "mime": mime, "primary": primary}


def clear(confirm: bool, primary: bool = False) -> dict:
    policy.require("clipboard.write", name="selection")
    _copy("--clear", *_selection(primary))
    return {"cleared": True, "primary": primary}
