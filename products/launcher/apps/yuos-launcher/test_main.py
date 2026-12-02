"""Native identity contracts exercise the same embedded backend and SDK."""

import json
import os
from pathlib import Path
from unittest import mock

import pytest

from test_support import authenticated_mcp_params, load_local_module

PRODUCT = Path(__file__).resolve().parents[2]
NATIVE = PRODUCT / "native/yuos-launcher"
MANIFEST = Path(__file__).with_name("app.json")


@pytest.fixture
def service(monkeypatch, tmp_path):
    monkeypatch.setenv("YUOS_DATA_DIR", str(tmp_path / "data"))
    monkeypatch.setenv("YUOS_APP_MANIFEST", str(MANIFEST))
    backend = load_local_module(
        PRODUCT / "apps/launcher/main.py", "native_launcher_backend",
        clear_modules=(),
    )
    exec(compile((NATIVE / "mcp_server.py").read_text(), "<native-mcp>", "exec"),
         backend.__dict__)
    return backend


def call(service, tool, arguments):
    return service.app._handle_request(
        "tools/call",
        authenticated_mcp_params({"name": f"launcher.{tool}", "arguments": arguments}),
        True,
    )




@pytest.mark.parametrize("tool,args", [
    ("find", {"query": "editor"}), ("list", {}), ("open", {"app_id": "Editor"}),
    ("recent", {}),
])
def test_all_native_tools_require_authenticated_context(service, tool, args):
    with pytest.raises(Exception, match="missing authenticated"):
        service.app._handle_request(
            "tools/call", {"name": f"launcher.{tool}", "arguments": args}, True,
        )


@pytest.mark.parametrize("value,expected", [(-4, 1), (0, 1), (10, 10), (99, 50)])
def test_find_contract_clamps_limit(service, value, expected):
    with mock.patch.object(service, "find", return_value={"matches": []}) as find:
        assert not call(service, "find", {"query": "Editor", "limit": value}).get("isError")
    find.assert_called_once_with("Editor", expected)


def test_list_preserves_hidden_and_recent_limits(service):
    with mock.patch.object(service, "list_apps", return_value={}) as listing:
        call(service, "list", {"include_hidden": True})
    listing.assert_called_once_with(include_hidden=True)
    with mock.patch.object(service, "recent", return_value={}) as recent:
        call(service, "recent", {"limit": 1000})
    recent.assert_called_once_with(200)










def test_staged_native_embeds_canonical_product_source(tmp_path):
    stage = load_local_module(PRODUCT.parents[1] / "tools/stage_native.py",
                              "launcher_stage_native")
    assert stage.stage("launcher", tmp_path) == ["yuos-launcher"]
    staged = tmp_path / "yuos-launcher"
    assert (staged / "mcp_backend.py").read_bytes() == (
        PRODUCT / "apps/launcher/main.py"
    ).read_bytes()
    assert (staged / "LICENSE.md").is_file()
    assert (staged / "data/com.yuos.Launcher.desktop").is_file()
    assert '"app", "launcher"' not in (staged / "src/mcp.rs").read_text()


def test_native_asset_cannot_escape_product_or_destination(tmp_path):
    stage = load_local_module(PRODUCT.parents[1] / "tools/stage_native.py",
                              "launcher_asset_stager")
    for assets in ({"../escape": "apps/launcher/main.py"}, {"valid": "../other/main.py"}):
        with pytest.raises(ValueError, match="Native asset"):
            stage.stage_assets(PRODUCT, {"native_assets": {"launcher": assets}},
                               "launcher", tmp_path)
