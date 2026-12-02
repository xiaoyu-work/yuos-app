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




def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
