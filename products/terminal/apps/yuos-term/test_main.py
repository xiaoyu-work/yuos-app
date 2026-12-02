"""Native Terminal identity, exact grants and descriptor staging."""

import json
from pathlib import Path

from test_support import load_local_module

PRODUCT = Path(__file__).resolve().parents[2]
ROOT = PRODUCT.parents[1]




def test_staging_keeps_exec_and_native_terminal_separate(tmp_path):
    stage = load_local_module(ROOT / "tools/stage.py", "terminal_stage")
    assert set(stage.stage("terminal", tmp_path)) == {"exec", "yuos-term"}
    installed = tmp_path / "usr/lib/yuos/apps"
    assert {p.name for p in (installed / "yuos-term").iterdir()} == {"app.json", "web", "web-ui.json"}
    assert (installed / "exec/main.py").read_bytes() == (PRODUCT / "apps/exec/main.py").read_bytes()
    assert not (installed / "yuos-term/proc").exists()
