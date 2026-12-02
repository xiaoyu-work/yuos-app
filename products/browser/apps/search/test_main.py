"""Tests for the explicit-provider search App."""

import ast
import json
import pathlib
import urllib.error
import urllib.parse
from unittest import mock

import pytest

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"
TOOL_NAMES = ["search.web", "search.image"]

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_search_main",
    clear_modules=(),
)


class _Response:
    def __init__(self, payload: object):
        self.body = json.dumps(payload).encode("utf-8")
        self.read_limit = None

    def __enter__(self):
        return self

    def __exit__(self, *_args):
        return False

    def read(self, limit: int) -> bytes:
        self.read_limit = limit
        return self.body


def _server_bindings() -> dict[str, ast.FunctionDef]:
    bindings: dict[str, ast.FunctionDef] = {}
    for node in ast.parse(SERVER_PATH.read_text(encoding="utf-8")).body:
        if not isinstance(node, ast.FunctionDef):
            continue
        for decorator in node.decorator_list:
            if (
                isinstance(decorator, ast.Call)
                and isinstance(decorator.func, ast.Attribute)
                and isinstance(decorator.func.value, ast.Name)
                and decorator.func.value.id == "app"
                and decorator.func.attr == "tool"
                and len(decorator.args) == 1
                and isinstance(decorator.args[0], ast.Constant)
                and isinstance(decorator.args[0].value, str)
            ):
                bindings[decorator.args[0].value] = node
    return bindings


def _credential_values(name: str) -> tuple[str, None]:
    return {
        "GOOGLE_SEARCH_API_KEY": "google-key",
        "GOOGLE_SEARCH_ENGINE_ID": "google-cx",
        "BRAVE_SEARCH_API_KEY": "brave-key",
    }[name], None


def _google_web_payload() -> dict[str, object]:
    return {
        "searchInformation": {"totalResults": "12345"},
        "items": [
            {
                "title": "Example Result",
                "link": "https://example.com",
                "snippet": "An example snippet.",
            }
        ],
    }


def _brave_image_payload() -> dict[str, object]:
    return {
        "results": [
            {
                "title": "Brave Image",
                "url": "https://example.com/image.jpg",
                "thumbnail": {"src": "https://example.com/thumb.jpg"},
                "properties": {"width": 1280, "height": 720},
                "source": "example.com",
            }
        ]
    }






@pytest.mark.parametrize(
    ("query", "max_results", "message"),
    [
        ("", 5, "query must"),
        ("   ", 5, "query must"),
        (None, 5, "query must"),
        ("x" * (main.MAX_QUERY_CHARS + 1), 5, "query must"),
        ("query", 0, "max_results must"),
        ("query", 11, "max_results must"),
        ("query", True, "max_results must"),
        ("query", "5", "max_results must"),
    ],
)
def test_request_arguments_are_rejected_before_credentials(
    query,
    max_results,
    message,
):
    with mock.patch.object(main, "load_credential") as load:
        with pytest.raises(ValueError, match=message):
            main.web("google", query, max_results)

    load.assert_not_called()






def test_inherited_secret_environment_is_not_a_credential_fallback():
    with mock.patch.dict(
        main.os.environ,
        {
            "GOOGLE_SEARCH_API_KEY": "inherited-key",
            "GOOGLE_SEARCH_ENGINE_ID": "inherited-cx",
        },
    ), mock.patch.object(
        main,
        "load_credential",
        return_value=(None, "credential unavailable"),
    ) as load:
        with pytest.raises(RuntimeError, match="credential unavailable"):
            main.web("google", "query")

    load.assert_called_once_with("GOOGLE_SEARCH_API_KEY")










