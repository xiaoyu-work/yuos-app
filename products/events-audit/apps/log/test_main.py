import ast
import inspect
import json
import os
import re
import sys
from collections.abc import Callable
from pathlib import Path
from unittest import mock

import pytest

from test_support import authenticated_mcp_params, load_local_module


APP_DIR = Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"

main = load_local_module(APP_DIR / "main.py", "yuos_test_log_main")


@pytest.fixture(params=["direct", "mcp"])
def dispatch(request):
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {"YUOS_APP_MANIFEST": str(MANIFEST_PATH)},
    ):
        server = load_local_module(SERVER_PATH, "yuos_test_log_server")
        listed = server.app._handle_request("tools/list", {}, True)
        assert {tool["name"] for tool in listed["tools"]} == {
            "log.read", "log.tail", "log.search", "log.write",
        }

        def call(command, *args, **kwargs):
            function = getattr(main, command)
            if request.param == "direct":
                return function(*args, **kwargs)
            arguments = inspect.signature(function).bind(*args, **kwargs).arguments
            response = server.app._handle_request(
                "tools/call",
                authenticated_mcp_params({
                    "name": f"log.{command}", "arguments": arguments,
                }),
                True,
            )
            return response["structuredContent"]

        yield call


@pytest.fixture
def log_file(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    path = tmp_path / "audit.jsonl"
    monkeypatch.setattr(main, "LOG_DIR", str(tmp_path))
    monkeypatch.setattr(main, "LOG_FILE", str(path))
    return path


def _store_entries(path: Path, entries: list[dict[str, object]]) -> None:
    path.write_text(
        "".join(f"{json.dumps(entry)}\n" for entry in entries),
        encoding="utf-8",
    )


def _handler_contracts() -> dict[str, tuple[list[str], dict[str, object]]]:
    contracts = {}
    for node in ast.parse(SERVER_PATH.read_text(encoding="utf-8")).body:
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        tool_name = None
        for decorator in node.decorator_list:
            if (
                isinstance(decorator, ast.Call)
                and isinstance(decorator.func, ast.Attribute)
                and decorator.func.attr == "tool"
                and len(decorator.args) == 1
                and isinstance(decorator.args[0], ast.Constant)
            ):
                tool_name = decorator.args[0].value
        if tool_name is None:
            continue
        names = [argument.arg for argument in node.args.args]
        default_names = names[len(names) - len(node.args.defaults) :]
        contracts[tool_name] = (
            names,
            {
                name: ast.literal_eval(default)
                for name, default in zip(
                    default_names,
                    node.args.defaults,
                    strict=True,
                )
            },
        )
        assert all(argument.annotation is not None for argument in node.args.args)
    return contracts






















def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
