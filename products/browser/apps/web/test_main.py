"""Web App contracts independent of the native browser engine."""

from pathlib import Path
from unittest import mock

import pytest

from yuos_sdk import mcp
from test_support import authenticated_mcp_params, load_local_module


APP_DIR = Path(__file__).parent
web = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_web_main",
    clear_modules=(),
)




@pytest.mark.parametrize("command,arguments,positionals", [
    ("read", {"url": "https://example.com"}, ["https://example.com"]),
    ("scrape", {"urls": ["https://example.com", "https://example.org"]},
     ["https://example.com", "https://example.org"]),
    ("screenshot", {"url": "https://example.com", "output": "/tmp/web-test.png"},
     ["https://example.com"]),
    ("submit", {"url": "https://example.com", "data": '{"q":"hello"}'},
     ["https://example.com"]),
    ("summarize", {"url": "https://example.com"}, ["https://example.com"]),
])
def test_manifest_mcp_tools_dispatch_to_existing_handlers(command, arguments, positionals):
    with mock.patch.object(mcp.App, "serve", autospec=True) as serve:
        mcp.serve_manifest_operations(web.run, APP_DIR / "app.json")
    app = serve.call_args.args[0]
    with mock.patch.object(web, f"_cmd_{command}", return_value={"operation": command}) as handler:
        result = app._handle_request(
            "tools/call",
            authenticated_mcp_params({"name": f"web.{command}", "arguments": arguments}),
            True,
        )
    assert result["structuredContent"] == {"operation": command}
    handler.assert_called_once()
    assert handler.call_args.args[0][:len(positionals)] == positionals






