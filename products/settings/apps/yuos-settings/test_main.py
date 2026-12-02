"""Native Settings management authority never includes its target Apps' grants."""

import json
from pathlib import Path
from test_support import load_local_module

PRODUCT = Path(__file__).resolve().parents[2]
ROOT = PRODUCT.parents[1]




def test_twelve_app_identities_remain_independent(tmp_path):
    stage = load_local_module(ROOT / "tools/stage.py", "settings_stage")
    installed = stage.stage("settings", tmp_path)
    assert len(installed) == 12 and len(set(installed)) == 12
    app = tmp_path / "usr/lib/yuos/apps/yuos-settings"
    assert {path.name for path in app.iterdir()} == {"app.json", "web", "web-ui.json"}
    assert json.loads((app / "app.json").read_text())["id"] == "yuos-settings"
