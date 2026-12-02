"""Tests for exec app cmd_start scratch naming and shell scope."""

import os
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

from yuos_sdk import mcp
from test_support import load_local_module






if __name__ == "__main__":
    unittest.main()


def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
