from pathlib import Path
from unittest import mock

import pytest

from test_support import load_local_module


main = load_local_module(
    Path(__file__).with_name("main.py"),
    "yuos_test_summarize_main",
)


def _response(text: str = "- First\n- Second\n- Third") -> object:
    return main.ai.AiResponse(
        text=text,
        model="test-model",
        provider="test-provider",
        usage=main.ai.Usage(input_tokens=10, output_tokens=20, units=30),
        budget=main.ai.Budget(
            period="2026-09",
            units_used=40,
            units_cap=100_000,
        ),
        review=main.ai.Review(safety="strict", prompt_redacted=False),
    )
















def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
