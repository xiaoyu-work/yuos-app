"""Tests for the headless browser search App."""

import pathlib
from unittest import mock

import pytest

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_search_main",
    clear_modules=(),
)


@pytest.mark.parametrize(
    ("query", "max_results", "engine", "message"),
    [
        ("", 5, "auto", "query must"),
        ("   ", 5, "auto", "query must"),
        (None, 5, "auto", "query must"),
        ("x" * (main.MAX_QUERY_CHARS + 1), 5, "auto", "query must"),
        ("query", 0, "auto", "max_results must"),
        ("query", 11, "auto", "max_results must"),
        ("query", True, "auto", "max_results must"),
        ("query", "5", "auto", "max_results must"),
        ("query", 5, "invalid", "engine must"),
    ],
)
def test_request_arguments_are_rejected_before_bridge(
    query,
    max_results,
    engine,
    message,
):
    with mock.patch.object(main.browser_bridge, "request") as bridge:
        with pytest.raises(ValueError, match=message):
            main.web(query, max_results, engine)

    bridge.assert_not_called()


def test_web_search_calls_browser_bridge():
    expected = {
        "query": "windows app linux",
        "engine": "google",
        "results": [{"title": "Windows App", "url": "https://learn.microsoft.com", "snippet": "..."}],
        "count": 1,
    }
    with mock.patch.object(main.browser_bridge, "request", return_value=expected) as bridge:
        assert main.web("  windows app linux  ") == expected

    bridge.assert_called_once_with(
        "search",
        kind="web",
        query="windows app linux",
        engine="auto",
        max_results=5,
        timeout_secs=main.DEFAULT_TIMEOUT_SECS,
    )










