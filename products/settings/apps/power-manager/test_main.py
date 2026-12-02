import json
import os
import pathlib
import sys
from unittest import mock

import pytest

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_power_manager_main",
    clear_modules=(),
)


ACTIONS = [
    "suspend", "hibernate", "hybrid-sleep", "suspend-then-hibernate",
    "reboot", "poweroff",
]


@pytest.fixture
def mcp_app():
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {
            "YUOS_APP_MANIFEST": str(pathlib.Path(__file__).with_name("app.json")),
        },
    ):
        server = load_local_module(
            pathlib.Path(__file__).with_name("server.py"),
            "yuos_test_power_manager_server",
        )
        yield server.app


def test_manifest_and_discovery_keep_confirmation_and_separate_power_scope(mcp_app):
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    assert set(tools) == {f"power-manager.{action}" for action in ["status", *ACTIONS]}
    listed = mcp_app._handle_request("tools/list", {}, True)
    assert {tool["name"] for tool in listed["tools"]} == set(tools)
    assert [
        (need["verb"], need["scope"]) for need in tools["power-manager.status"]["needs"]
    ] == [
        ("sys.observe", {"kind": "fixed", "scope": {"kind": "name", "value": "power"}}),
    ]
    for action in ACTIONS:
        tool = tools[f"power-manager.{action}"]
        assert tool["args"] == [{
            "name": "confirm", "kind": "bool", "required": True,
            "binding": "flag", "choices": [True],
        }]
        assert [
            (need["verb"], need["scope"]) for need in tool["needs"]
        ] == [("sys.power", {"kind": "wild"})]
