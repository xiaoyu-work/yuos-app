"""Network Doctor — interface, route, DNS and TCP diagnostics with standard tools."""

from __future__ import annotations

import json
import socket
import subprocess
import time

from yuos_sdk import policy


def _run(argv: list[str]) -> str:
    result = subprocess.run(argv, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    return result.stdout


def _split(target: str) -> tuple[str, int]:
    host, _, port = target.rpartition(":")
    return host.strip("[]"), int(port)


def _probe(target: str, attempts: int, timeout: float) -> list[dict]:
    host, port = _split(target)
    results = []
    for _ in range(attempts):
        started = time.monotonic()
        try:
            with socket.create_connection((host, port), timeout=timeout) as connection:
                peer = connection.getpeername()[0]
            results.append({
                "connected": True,
                "address": peer,
                "latency_ms": round((time.monotonic() - started) * 1000, 1),
            })
        except OSError as error:
            results.append({"connected": False, "error": str(error)})
    return results


def _interfaces() -> list:
    return json.loads(_run(["ip", "-json", "address", "show"]))


def _routes() -> dict:
    return {
        "ipv4": json.loads(_run(["ip", "-json", "-4", "route", "show"])),
        "ipv6": json.loads(_run(["ip", "-json", "-6", "route", "show"])),
    }


def _dns(host: str) -> dict:
    return {"target": host, "resolution": _run(["resolvectl", "query", "--legend=no", host]).splitlines()}


def interfaces() -> dict[str, object]:
    policy.require("sys.observe", name="network")
    return {"interfaces": _interfaces()}


def routes() -> dict[str, object]:
    policy.require("sys.observe", name="network")
    return _routes()


def dns(target: str) -> dict[str, object]:
    policy.require("net.resolve", host=target)
    return _dns(target)


def tcp(
    target: str,
    attempts: int = 3,
    timeout: float = 5.0,
) -> dict[str, object]:
    policy.require("net.resolve", host=target)
    policy.require("net.probe", host=target)
    return {"target": target, "attempts": _probe(target, attempts, float(timeout))}


def diagnose(target: str) -> dict[str, object]:
    policy.require("sys.observe", name="network")
    policy.require("net.resolve", host=target)
    policy.require("net.probe", host=target)
    host, _ = _split(target)
    return {
        "target": target,
        "interfaces": _interfaces(),
        "routes": _routes(),
        "dns": _dns(host),
        "tcp": _probe(target, 1, 5.0),
    }