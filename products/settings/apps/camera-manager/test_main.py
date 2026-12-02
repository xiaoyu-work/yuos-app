import json
import os
import pathlib
import sys
from unittest import mock

import pytest

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_camera_manager_main",
    clear_modules=(),
)


@pytest.fixture
def mcp_app():
    manifest_path = pathlib.Path(__file__).with_name("app.json")
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {"YUOS_APP_MANIFEST": str(manifest_path)}
    ):
        server = load_local_module(
            pathlib.Path(__file__).with_name("server.py"),
            "yuos_test_camera_manager_server",
        )
        yield server.app


def test_mcp_discovery_and_manifest_scopes(mcp_app):
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    assert set(tools) == {"camera-manager.status", "camera-manager.capture"}
    listed = mcp_app._handle_request("tools/list", {}, True)
    assert {tool["name"] for tool in listed["tools"]} == set(tools)
    assert [
        (need["verb"], need["scope"])
        for need in tools["camera-manager.status"]["needs"]
    ] == [
        ("sys.observe", {"kind": "fixed", "scope": {"kind": "name", "value": "camera"}}),
    ]
    assert [
        (need["verb"], need["scope"])
        for need in tools["camera-manager.capture"]["needs"]
    ] == [
        ("device.camera", {"kind": "fixed", "scope": {"kind": "name", "value": "capture"}}),
        ("fs.write", {"kind": "from-arg", "arg": "destination"}),
    ]
