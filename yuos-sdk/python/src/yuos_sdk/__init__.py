"""yuos_sdk — official Yu OS SDK, Python edition.

Public modules
--------------
- :mod:`yuos_sdk.app`       — mark the ``@command`` and ``@desktop``
  functions Yu OS starts for the App's command line and desktop window.
- :mod:`yuos_sdk.ai`        — the user's configured models.
- :mod:`yuos_sdk.app_calls` — call mutually declared App MCP tools.
- :mod:`yuos_sdk.gui`       — desktop GUI bootstrap: the kernel context
  handed to an app launched via ``yu app <id> --gui`` (toolkit-agnostic).
- :mod:`yuos_sdk.mcp`       — manifest-bound MCP App service runtime.
- :mod:`yuos_sdk.memory`    — OS memory store and recall.
- :mod:`yuos_sdk.kernel`    — cancellable installed-CLI primitive transport.
- :mod:`yuos_sdk.objects`   — pure App object identifiers, without discovery,
  filesystem access, or dispatch.
- :mod:`yuos_sdk.generated` — typed wire bindings emitted from the
  wire-v1 JSON Schemas.
"""

from . import (
    ai,
    app,
    app_calls,
    atomic,
    browser_bridge,
    canonical_argv,
    channels,
    credentials,
    env_scrub,
    events,
    gui,
    kernel,
    manifest,
    mcp,
    memory,
    objects,
    paths,
    snapshot,
)

__all__ = [
    "ai",
    "app",
    "app_calls",
    "atomic",
    "browser_bridge",
    "canonical_argv",
    "channels",
    "credentials",
    "env_scrub",
    "events",
    "gui",
    "kernel",
    "manifest",
    "mcp",
    "memory",
    "objects",
    "paths",
    "snapshot",
]
__version__ = "0.1.0.dev2026120210"
