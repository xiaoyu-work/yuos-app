"""Hardened outbound HTTP helper used by every gateway app."""

from __future__ import annotations

import ipaddress
import http.client
import io
import math
import os
import re
import socket
import ssl
import urllib.error
import urllib.parse
import urllib.request
from typing import Mapping, Optional, Tuple

try:
    from . import policy
except Exception:  # pragma: no cover
    policy = None  # type: ignore[assignment]

try:
    from . import egress
except Exception:  # pragma: no cover

    class _NoEgress:
        @staticmethod
        def available() -> bool:
            return False

        @staticmethod
        def create_connection(host, port, timeout=None):
            raise RuntimeError("yuos_sdk.egress is unavailable")

    egress = _NoEgress()  # type: ignore[assignment]


class EgressError(Exception):
    """Base class for egress failures raised by :func:`safe_urlopen`."""


class EgressBlocked(EgressError):
    """Egress refused locally (scheme, private host, redirect, …)."""


_PRIVATE_OK_ENV = "YUOS_GATEWAY_ALLOW_PRIVATE"
_MAX_CONNECT_TARGETS = 8
_HTTP_TOKEN = re.compile(r"^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$")
_BROKERED_TARGET: tuple = ("brokered", 0, 0, ())


class _NoRedirectHandler(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):  # noqa: D401
        return None


_OPENER = urllib.request.build_opener(
    urllib.request.ProxyHandler({}),
    _NoRedirectHandler(),
)


def _allow_private() -> bool:
    val = os.environ.get(_PRIVATE_OK_ENV, "")
    return val.strip().lower() in {"1", "true", "yes", "on"}


def _is_private_address(addr: str) -> bool:
    try:
        ip = ipaddress.ip_address(addr)
    except ValueError:
        return False
    return (
        not ip.is_global
        or ip.is_private
        or ip.is_loopback
        or ip.is_link_local
        or ip.is_multicast
        or ip.is_reserved
        or ip.is_unspecified
    )


def _parse_target(url: str) -> Tuple[str, str, int, str]:
    if not isinstance(url, str) or not url.strip():
        raise EgressBlocked("URL must be a non-empty string")
    try:
        parsed = urllib.parse.urlparse(url)
    except ValueError as exc:
        raise EgressBlocked(f"invalid URL: {exc}") from None
    scheme = (parsed.scheme or "").lower()
    if scheme not in {"http", "https"}:
        raise EgressBlocked(
            f"scheme {scheme!r} not allowed; only http/https are permitted"
        )
    try:
        if parsed.username is not None or parsed.password is not None:
            raise EgressBlocked("URL userinfo is not permitted")
        host = (parsed.hostname or "").rstrip(".").lower()
        if not host:
            raise EgressBlocked("URL has no hostname")
        parsed_port = parsed.port
        if parsed_port is None:
            port = 443 if scheme == "https" else 80
        else:
            port = parsed_port
    except ValueError as exc:
        raise EgressBlocked(f"invalid URL authority: {exc}") from None
    if not 1 <= port <= 65535:
        raise EgressBlocked("URL port is outside 1..65535")
    path = urllib.parse.urlunsplit(("", "", parsed.path or "/", parsed.query, ""))
    return scheme, host, port, path


def _resolve_targets(host: str, port: int) -> list[tuple[int, int, int, tuple]]:
    if egress.available():
        return [_BROKERED_TARGET]
    try:
        infos = socket.getaddrinfo(
            host,
            port,
            family=socket.AF_UNSPEC,
            type=socket.SOCK_STREAM,
            proto=socket.IPPROTO_TCP,
        )
    except socket.gaierror as exc:
        raise EgressBlocked(f"DNS resolution failed for host {host!r}: {exc}") from None

    targets: list[tuple[int, int, int, tuple]] = []
    seen: set[tuple[int, tuple]] = set()
    for info in infos:
        family, socktype, proto, _canonname, sockaddr = info
        if family not in {socket.AF_INET, socket.AF_INET6} or not sockaddr:
            continue
        key = (family, sockaddr)
        if key in seen:
            continue
        seen.add(key)
        targets.append((family, socktype, proto, sockaddr))
    if not targets:
        raise EgressBlocked(f"DNS resolution returned no usable address for {host!r}")

    if not _allow_private():
        for _family, _socktype, _proto, sockaddr in targets:
            ip = sockaddr[0]
            if _is_private_address(ip):
                raise EgressBlocked(
                    f"host {host!r} resolves to non-public address {ip!r}; "
                    f"set {_PRIVATE_OK_ENV}=1 to override"
                )
    return targets[:_MAX_CONNECT_TARGETS]


def _open_pinned_socket(
    target: tuple[int, int, int, tuple],
    timeout: float,
    host: str = "",
    port: int = 0,
) -> socket.socket:
    if target is _BROKERED_TARGET:
        return egress.create_connection(host, port, timeout)
    family, socktype, proto, sockaddr = target
    sock = socket.socket(family, socktype, proto)
    try:
        sock.settimeout(timeout)
        if proto == socket.IPPROTO_TCP:
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        sock.connect(sockaddr)
        return sock
    except Exception:
        sock.close()
        raise


class _PinnedHTTPConnection(http.client.HTTPConnection):
    def __init__(self, host: str, port: int, target, timeout: float):
        super().__init__(host, port=port, timeout=timeout)
        self._pinned_target = target

    def connect(self) -> None:
        if self._tunnel_host:
            raise EgressBlocked("HTTP CONNECT tunnels are not permitted")
        self.sock = _open_pinned_socket(
            self._pinned_target,
            self.timeout,
            self.host,
            self.port,
        )


_TLS_CONTEXT = ssl.create_default_context()
try:
    _TLS_CONTEXT.set_alpn_protocols(["http/1.1"])
except NotImplementedError:  # pragma: no cover
    pass


class _PinnedHTTPSConnection(http.client.HTTPSConnection):
    def __init__(self, host: str, port: int, target, timeout: float):
        super().__init__(
            host,
            port=port,
            timeout=timeout,
            context=_TLS_CONTEXT,
        )
        self._pinned_target = target

    def connect(self) -> None:
        if self._tunnel_host:
            raise EgressBlocked("HTTPS CONNECT tunnels are not permitted")
        raw_sock = _open_pinned_socket(self._pinned_target, self.timeout)
        try:
            self.sock = self._context.wrap_socket(
                raw_sock,
                server_hostname=self.host,
            )
        except Exception:
            raw_sock.close()
            raise


class _ConnectFailure(Exception):
    def __init__(self, reason: BaseException):
        super().__init__(str(reason))
        self.reason = reason


def _request_once(
    scheme: str,
    host: str,
    port: int,
    path: str,
    target: tuple[int, int, int, tuple],
    method: str,
    headers: Mapping[str, str],
    body: Optional[bytes],
    timeout: float,
    url: str,
) -> Tuple[int, dict[str, str], bytes]:
    connection_cls = (
        _PinnedHTTPSConnection if scheme == "https" else _PinnedHTTPConnection
    )
    connection = connection_cls(host, port, target, timeout)
    try:
        try:
            connection.connect()
        except (OSError, http.client.HTTPException) as exc:
            raise _ConnectFailure(exc) from exc
        try:
            connection.request(method, path, body=body, headers=dict(headers))
            response = connection.getresponse()
            raw = response.read()
            status = response.status
            if not 200 <= status < 300:
                raise urllib.error.HTTPError(
                    url,
                    status,
                    response.reason,
                    response.headers,
                    io.BytesIO(raw),
                )
            return status, {k: v for k, v in response.headers.items()}, raw
        except urllib.error.HTTPError:
            raise
        except (ValueError, http.client.InvalidURL):
            raise
        except (OSError, http.client.HTTPException) as exc:
            raise urllib.error.URLError(exc) from exc
    finally:
        connection.close()


def _validate_headers(headers: Mapping[str, str]) -> dict[str, str]:
    out: dict[str, str] = {}
    for key, value in headers.items():
        if not isinstance(key, str) or not isinstance(value, str):
            raise EgressBlocked("request header names and values must be strings")
        if not _HTTP_TOKEN.fullmatch(key) or any(char in value for char in "\r\n\0"):
            raise EgressBlocked("request contains an invalid header")
        lowered = key.strip().lower()
        if lowered in {"host", "proxy-authorization", "proxy-connection"}:
            raise EgressBlocked(f"request header {key!r} is not permitted")
        out[key] = str(value)
    return out


def _resolved_ips(host: str) -> list[str]:
    targets = _resolve_targets(host, 443)
    out: list[str] = []
    for _family, _socktype, _proto, sockaddr in targets:
        ip = sockaddr[0]
        if ip and ip not in out:
            out.append(ip)
    return out


def safe_tls_connect(
    host: str,
    port: int = 443,
    *,
    timeout: float = 30.0,
    verb_id: str,
) -> ssl.SSLSocket:
    if not isinstance(host, str):
        raise EgressBlocked("host must be a string")
    host = host.strip().rstrip(".").lower()
    if not host or any(char in host for char in "/\\@?#\r\n\0"):
        raise EgressBlocked("host is invalid")
    if isinstance(port, bool):
        raise EgressBlocked("port must be an integer")
    try:
        port = int(port)
    except (TypeError, ValueError):
        raise EgressBlocked("port must be an integer") from None
    if not 1 <= port <= 65535:
        raise EgressBlocked("port is outside 1..65535")
    try:
        timeout = float(timeout)
    except (TypeError, ValueError):
        raise EgressBlocked("timeout must be a positive number") from None
    if timeout <= 0 or not math.isfinite(timeout):
        raise EgressBlocked("timeout must be a positive number")
    if not _allow_private() and _is_private_address(host):
        raise EgressBlocked(
            f"host {host!r} is a non-public address; "
            f"set {_PRIVATE_OK_ENV}=1 to override"
        )
    if policy is None:
        raise EgressBlocked(
            "yuos_sdk.policy unavailable; refusing outbound connection"
        )
    _ = verb_id
    scope_host = f"[{host}]:{port}" if ":" in host else f"{host}:{port}"
    policy.require("net.dial", host=scope_host)

    targets = _resolve_targets(host, port)
    last_error: Optional[BaseException] = None
    for target in targets:
        raw_sock: Optional[socket.socket] = None
        try:
            raw_sock = _open_pinned_socket(target, timeout, host, port)
            tls_sock = _TLS_CONTEXT.wrap_socket(raw_sock, server_hostname=host)
            tls_sock.settimeout(timeout)
            return tls_sock
        except (OSError, ValueError) as exc:
            last_error = exc
            if raw_sock is not None:
                raw_sock.close()
    raise urllib.error.URLError(last_error or "all validated addresses failed")


def safe_urlopen(
    method: str,
    url: str,
    *,
    headers: Optional[Mapping[str, str]] = None,
    body: Optional[bytes] = None,
    timeout: float = 30.0,
    verb_id: str,
    name: Optional[str] = None,  # noqa: ARG001
) -> Tuple[int, dict[str, str], bytes]:
    scheme, host, port, path = _parse_target(url)
    if not _allow_private() and _is_private_address(host):
        raise EgressBlocked(
            f"host {host!r} is a non-public address; "
            f"set {_PRIVATE_OK_ENV}=1 to override"
        )

    if policy is None:
        raise EgressBlocked(
            "yuos_sdk.policy unavailable; refusing outbound request"
        )
    _ = verb_id
    scope_host = f"[{host}]:{port}" if ":" in host else f"{host}:{port}"
    policy.require("net.dial", host=scope_host)

    if not isinstance(method, str) or not method.strip():
        raise EgressBlocked("HTTP method must be a non-empty string")
    method = method.strip().upper()
    if not _HTTP_TOKEN.fullmatch(method):
        raise EgressBlocked("HTTP method contains invalid characters")
    try:
        timeout = float(timeout)
    except (TypeError, ValueError):
        raise EgressBlocked("timeout must be a positive number") from None
    if timeout <= 0 or not math.isfinite(timeout):
        raise EgressBlocked("timeout must be a positive number")
    if body is not None:
        if not isinstance(body, (bytes, bytearray, memoryview)):
            raise EgressBlocked("request body must be bytes")
        body = bytes(body)

    safe_headers = _validate_headers(headers or {})
    targets = _resolve_targets(host, port)
    last_error: Optional[BaseException] = None
    for target in targets:
        try:
            return _request_once(
                scheme,
                host,
                port,
                path,
                target,
                method,
                safe_headers,
                body,
                timeout,
                url,
            )
        except urllib.error.HTTPError:
            raise
        except (ValueError, http.client.InvalidURL):
            raise EgressBlocked("invalid HTTP request") from None
        except _ConnectFailure as exc:
            last_error = exc.reason
    raise urllib.error.URLError(last_error or "all validated addresses failed")


def parsed_host(url: str) -> Optional[str]:
    try:
        parsed = urllib.parse.urlparse(url)
        if parsed.username is not None or parsed.password is not None:
            return None
        host = (parsed.hostname or "").rstrip(".").lower()
    except (TypeError, ValueError):
        return None
    return host or None


__all__ = [
    "safe_tls_connect",
    "safe_urlopen",
    "parsed_host",
    "EgressBlocked",
    "EgressError",
]
