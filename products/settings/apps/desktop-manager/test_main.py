import json
import pathlib

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_desktop_manager_main",
    clear_modules=(),
)


def test_manifest_keeps_separate_observe_window_and_exact_launch_scopes():
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    actual = {
        name: [(need["verb"], need["scope"]) for need in tool["needs"]]
        for name, tool in tools.items()
    }
    window = [
        ("desktop.window", {"kind": "fixed", "scope": {"kind": "name", "value": "control"}}),
    ]
    assert actual == {
        "desktop-manager.list": [
            ("sys.observe", {"kind": "fixed", "scope": {"kind": "name", "value": "desktop"}}),
        ],
        "desktop-manager.focus": window,
        "desktop-manager.close": window,
        "desktop-manager.restart": [
            *window, ("desktop.launch", {"kind": "from-arg", "arg": "app_id"}),
        ],
    }
