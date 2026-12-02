import json
import os
import pathlib
import sys
from unittest import mock

import pytest

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_location_manager_main",
    clear_modules=(),
)


@pytest.fixture
def mcp_app():
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {
            "YUOS_APP_MANIFEST": str(pathlib.Path(__file__).with_name("app.json")),
        },
    ):
        server = load_local_module(
            pathlib.Path(__file__).with_name("server.py"),
            "yuos_test_location_manager_server",
        )
        yield server.app


def test_manifest_and_sdk_discovery_preserve_accuracy_and_location_grant(mcp_app):
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    tools = manifest["mcp"]["tools"]
    expected = {"location-manager.locate", "location-manager.timezone"}
    assert {tool["name"] for tool in tools} == expected
    listed = mcp_app._handle_request("tools/list", {}, True)
    assert {tool["name"] for tool in listed["tools"]} == expected
    for tool in tools:
        assert tool["args"] == [{
            "name": "accuracy", "kind": "name", "required": False,
            "default": "city",
            "choices": ["country", "city", "neighborhood", "street", "exact"],
        }]
        assert [
            (need["verb"], need["scope"]) for need in tool["needs"]
        ] == [("device.location", {"kind": "wild"})]
