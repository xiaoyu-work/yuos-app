"""Headless standalone Yu Mail contracts; no Thunderbird, GUI or live models."""

import json
import os
from pathlib import Path
import tempfile
import unittest
import uuid
from unittest.mock import patch

from test_support import load_local_module


email = load_local_module(
    Path(__file__).with_name("main.py"), "yuos_test_email_main", clear_modules=("_shared", "transport"),
)
DEFAULT_ACCOUNT = email.DEFAULT_ACCOUNT_ID
ALICE = f"{email.DEFAULT_PROFILE}:alice_example_com"




if __name__ == "__main__":
    unittest.main()


def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
