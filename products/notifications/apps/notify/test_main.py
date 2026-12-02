from __future__ import annotations

import json
from pathlib import Path


APP = Path(__file__).parent


def test_manifest_preserves_aliases_bindings_scopes_and_declares_the_history_change():
    manifest = json.loads((APP / "app.json").read_text())
    assert (manifest["id"], manifest["version"], manifest["runtime"]) == ("notify", "0.2.0", "python")
    assert "operations" not in manifest
    assert manifest["mcp"]["entry"] == "server.py"
    assert manifest["mcp"]["access"] == {"system_agent": True}
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    assert set(tools) == {"notify.send", "notify.list"}
    for tool, verb in [("notify.send", "ui.notify"), ("notify.list", "data.inbox.read")]:
        assert tools[tool]["needs"] == [{
            "verb": verb, "scope": {"kind": "wild"}, "why": tools[tool]["needs"][0]["why"],
        }]
        assert tools[tool]["needs"][0]["why"]["en"]
        assert "JSON" in tools[tool]["summary"]["en"]
    send_args = {arg["name"]: arg for arg in tools["notify.send"]["args"]}
    assert send_args["message"]["binding"] == "positional"
    assert send_args["urgent"]["binding"] == "flag"
    assert send_args["urgent"]["default"] is False
    assert tools["notify.list"]["args"][0]["binding"] == "flag"
    assert tools["notify.list"]["args"][0]["default"] == 20
