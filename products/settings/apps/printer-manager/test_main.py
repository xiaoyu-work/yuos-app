import json
import pathlib

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_printer_manager_main",
    clear_modules=(),
)


def test_manifest_keeps_separate_scopes_and_cancel_confirmation():
    manifest = json.loads(pathlib.Path(__file__).with_name("app.json").read_text())
    assert "operations" not in manifest
    tools = {tool["name"]: tool for tool in manifest["mcp"]["tools"]}
    for action, verb, scope in [
        ("status", "sys.observe", "printing"),
        ("capabilities", "sys.observe", "printing"),
        ("jobs", "device.printer", "observe"),
        ("print", "device.printer", "print"),
        ("cancel", "device.printer", "control"),
    ]:
        expected = [(verb, {"kind": "fixed", "scope": {"kind": "name", "value": scope}})]
        if action == "print":
            expected.append(("fs.read", {"kind": "from-arg", "arg": "source"}))
        assert [
            (need["verb"], need["scope"]) for need in tools[f"printer-manager.{action}"]["needs"]
        ] == expected
    assert tools["printer-manager.cancel"]["args"][-1] == {
        "name": "confirm", "kind": "bool", "required": True,
        "binding": "flag", "choices": [True],
    }
