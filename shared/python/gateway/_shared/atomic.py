"""Atomic file-write helpers for gateway state files.

State files in gateway apps (telegram's ``state.json`` offset, any
PID files, JSONL queues for inbound dedup) must survive a crash in
the middle of a write. The naive ``open(..., 'w'); f.write(...)``
pattern leaks zero-length / half-written files when the process dies
during the write — and that file is exactly the one the next run
will refuse to parse.

The recipe used here is the standard one:

1. Write payload bytes to ``<target>.tmp``.
2. Flush the FD and ``fsync`` it so the bytes hit the disk.
3. Atomically ``rename`` ``.tmp`` over ``<target>``.
4. ``fsync`` the *directory* so the rename is durable across power
   loss too. (POSIX only — Windows doesn't expose dir fsync and we
   fall back to the rename-is-atomic semantics it does provide.)

That sequence guarantees a reader sees either the previous complete
version or the new complete version, never a half file.
"""

from __future__ import annotations

import importlib.util
import os
from pathlib import Path
import sys
from typing import Any, Iterable


def _load_core_atomic():
    existing = sys.modules.get("_shared.atomic")
    if existing is not None and existing is not sys.modules.get(__name__):
        return existing
    core_path = Path(__file__).resolve().parents[2] / "_shared" / "atomic.py"
    spec = importlib.util.spec_from_file_location("_shared._core_atomic", core_path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {core_path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


_core = _load_core_atomic()


def _fsync_dir(path: str) -> None:
    """fsync the directory containing ``path``."""
    dirpath = os.path.dirname(os.path.abspath(path)) or "."
    _core._fsync_dir(dirpath)


def atomic_write_bytes(path: str, data: bytes, *, mode: int = 0o600) -> None:
    """Write ``data`` to ``path`` atomically with private default permissions."""
    _core.atomic_write_bytes(path, data, mode=mode)


def atomic_write_text(path: str, text: str, *, mode: int = 0o600) -> None:
    """Convenience wrapper around :func:`atomic_write_bytes` for text."""
    _core.atomic_write_text(path, text, mode=mode)


def atomic_write_json(path: str, payload: Any, *, mode: int = 0o600) -> None:
    """Serialise ``payload`` as JSON, then :func:`atomic_write_bytes`."""
    _core.atomic_write_json(path, payload, indent=None, mode=mode)


def atomic_write_jsonl(
    path: str, records: Iterable[Any], *, mode: int = 0o600
) -> None:
    """Write each ``records`` element as one JSON line, atomically."""
    _core.atomic_write_jsonl(path, records, mode=mode)


__all__ = [
    "atomic_write_bytes",
    "atomic_write_text",
    "atomic_write_json",
    "atomic_write_jsonl",
]
