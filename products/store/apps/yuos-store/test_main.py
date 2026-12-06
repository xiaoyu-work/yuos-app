"""Preserve the native Store's independent, read-only package contract."""

import json
from pathlib import Path
from test_support import load_local_module

PRODUCT = Path(__file__).resolve().parents[2]
ROOT = PRODUCT.parents[1]




def test_staging_keeps_store_standalone(tmp_path):
    stage = load_local_module(ROOT / "tools/stage.py", "store_stage")
    assert set(stage.stage("store", tmp_path)) == {"yuos-store"}
    installed = tmp_path / "usr/lib/yuos/apps"
    assert {path.name for path in (installed / "yuos-store").iterdir()} == {"app.json", "web", "web-ui.json"}
