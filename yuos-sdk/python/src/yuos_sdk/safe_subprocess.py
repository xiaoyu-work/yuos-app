"""Hardened :mod:`subprocess` wrappers for gateway apps."""

from __future__ import annotations

import json
import os
import subprocess
from typing import Iterable, Mapping, Optional, Sequence, Tuple


DEFAULT_ENV_ALLOWLIST: Tuple[str, ...] = (
    "HOME",
    "YUOS_HOME",
    "USER",
    "LOGNAME",
    "PATH",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "TZ",
    "YUOS_SESSION",
    "YUOS_DATA_DIR",
    "YUOS_PROC_DATA_DIR",
    "YUOS_APP_ID",
    "YUOS_PERMS_MODE",
    "YUOS_BIN",
    "YUOS_VERSION",
    "SYSTEMROOT",
    "WINDIR",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMDATA",
    "USERPROFILE",
    "PATHEXT",
    "COMSPEC",
)


def _scrub_env(
    extra_allow: Iterable[str] = (),
    overrides: Optional[Mapping[str, str]] = None,
) -> dict[str, str]:
    allowed = set(DEFAULT_ENV_ALLOWLIST)
    allowed.update(extra_allow)
    env: dict[str, str] = {}
    for key in allowed:
        val = os.environ.get(key)
        if val is not None:
            env[key] = val
    if overrides:
        env.update({str(k): str(v) for k, v in overrides.items()})
    return env


def safe_subprocess(
    argv: Sequence[str],
    *,
    timeout: float,
    env_allowlist: Iterable[str] = (),
    env_overrides: Optional[Mapping[str, str]] = None,
    input_bytes: Optional[bytes] = None,
    check: bool = False,
) -> subprocess.CompletedProcess:
    if not argv:
        raise ValueError("argv must be non-empty")
    if timeout is None or timeout <= 0:
        raise ValueError("timeout must be a positive number")

    env = _scrub_env(env_allowlist, env_overrides)
    stdin = subprocess.PIPE if input_bytes is not None else subprocess.DEVNULL
    return subprocess.run(  # noqa: S603
        list(argv),
        stdin=stdin,
        input=input_bytes,
        capture_output=True,
        text=True,
        timeout=timeout,
        env=env,
        check=check,
        shell=False,
    )


def safe_credential_load(
    name: str,
    *,
    timeout: float = 10.0,
    yu_bin: str = "yu",
) -> Tuple[Optional[str], Optional[str]]:
    if not name or not str(name).strip():
        return None, "credential name required"

    try:
        proc = safe_subprocess(
            [yu_bin, "credential", "load", name],
            timeout=timeout,
        )
    except FileNotFoundError:
        return None, "yu binary not found on PATH"
    except subprocess.TimeoutExpired:
        return None, f"yu credential load timed out after {timeout}s"

    if proc.returncode != 0:
        return None, (
            f"yu credential load returned {proc.returncode} "
            f"(stderr suppressed to avoid leaking secret material)"
        )

    try:
        payload = json.loads(proc.stdout or "")
    except json.JSONDecodeError:
        return None, "credential payload not JSON (suppressed)"

    if not isinstance(payload, dict):
        return None, "credential payload not an object"
    if "error" in payload:
        return None, f"credential load failed: {payload.get('error', 'unknown')}"
    val = payload.get("value")
    if not isinstance(val, str) or not val.strip():
        return None, f"credential {name!r} missing 'value'"
    return val.strip(), None


__all__ = [
    "DEFAULT_ENV_ALLOWLIST",
    "safe_subprocess",
    "safe_credential_load",
]
