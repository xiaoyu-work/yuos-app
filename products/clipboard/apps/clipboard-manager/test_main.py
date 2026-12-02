import json
import pathlib

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_clipboard_manager_main",
    clear_modules=(),
)


def test_manifest_keeps_selection_scopes_source_read_and_confirmation():
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    for tool in manifest["mcp"]["tools"]:
        command = tool["name"].removeprefix("clipboard-manager.")
        verb = "clipboard.write" if command in ("write", "clear") else "clipboard.read"
        expected = [(verb, {"kind": "fixed", "scope": {"kind": "name", "value": "selection"}})]
        if command == "write":
            expected.append(("fs.read", {"kind": "from-arg", "arg": "source"}))
        assert [(need["verb"], need["scope"]) for need in tool["needs"]] == expected
        args = {arg["name"]: arg for arg in tool["args"]}
        assert args["primary"]["default"] is False
        if command == "clear":
            assert args["confirm"]["required"] is True
            assert args["confirm"]["choices"] == [True]
