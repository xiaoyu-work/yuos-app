#!/usr/bin/env python3
"""Synchronize dated 0.1.0.devYYYYMMDDNN SDK versions across Python and Rust."""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
SDK_ROOT = ROOT / "yuos-sdk"


def to_semver(display_version: str) -> str:
    match = re.fullmatch(r"([0-9]+\.[0-9]+\.[0-9]+)\.dev([0-9]{10,})", display_version)
    if match:
        return f"{match.group(1)}-dev.{match.group(2)}"
    return display_version


def stamp(display_version: str) -> str:
    semver_version = to_semver(display_version)

    pyproject = SDK_ROOT / "python/pyproject.toml"
    if pyproject.is_file():
        pyproject.write_text(
            re.sub(
                r'^version\s*=\s*"[^"]+"',
                f'version = "{display_version}"',
                pyproject.read_text(encoding="utf-8"),
                count=1,
                flags=re.MULTILINE,
            ),
            encoding="utf-8",
        )

    py_init = SDK_ROOT / "python/src/yuos_sdk/__init__.py"
    py_init.write_text(
        re.sub(
            r'^__version__\s*=\s*"[^"]+"',
            f'__version__ = "{display_version}"',
            py_init.read_text(encoding="utf-8"),
            count=1,
            flags=re.MULTILINE,
        ),
        encoding="utf-8",
    )

    rust_cargo = SDK_ROOT / "rust/Cargo.toml"
    rust_cargo.write_text(
        re.sub(
            r'^version\s*=\s*"[^"]+"',
            f'version = "{semver_version}"',
            rust_cargo.read_text(encoding="utf-8"),
            count=1,
            flags=re.MULTILINE,
        ),
        encoding="utf-8",
    )

    for lock in sorted((ROOT / "products").glob("*/native/**/Cargo.lock")):
        text = lock.read_text(encoding="utf-8")
        updated = re.sub(
            r'(name = "yuos-sdk"\nversion = )"[^"]+"',
            rf'\1"{semver_version}"',
            text,
        )
        if updated != text:
            lock.write_text(updated, encoding="utf-8")

    return semver_version


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: stamp_sdk_version.py <0.1.0.devYYYYMMDDNN>")
    stamp(sys.argv[1])


if __name__ == "__main__":
    main()
