import json
import pathlib

from test_support import load_local_module


main = load_local_module(
    pathlib.Path(__file__).with_name("main.py"),
    "yuos_test_clipboard_manager_main",
    clear_modules=(),
)




def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
