import ast
import inspect
import io
import json
import os
import pathlib
import urllib.error
from unittest import mock

import pytest

from test_support import load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"
URL = "https://example.test/resource"

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_net_main",
    clear_modules=(),
)


class _Response:
    def __init__(
        self,
        data: bytes,
        *,
        status: int = 200,
        headers: list[tuple[str, str]] | None = None,
        fail_after_reads: int | None = None,
        on_read=None,
    ):
        self._body = io.BytesIO(data)
        self._headers = headers or [("Content-Type", "text/plain")]
        self._fail_after_reads = fail_after_reads
        self._on_read = on_read
        self.status = status
        self.reads = 0
        self.exited = False

    def __enter__(self):
        return self

    def __exit__(self, *_args):
        self.exited = True

    def read(self, size: int) -> bytes:
        if self._on_read is not None:
            self._on_read()
        if self._fail_after_reads is not None and self.reads >= self._fail_after_reads:
            raise urllib.error.URLError("connection reset")
        self.reads += 1
        return self._body.read(size)

    def getheaders(self) -> list[tuple[str, str]]:
        return list(self._headers)


class _StringSubclass(str):
    pass


def _mcp_bindings(source: str) -> dict[str, list[ast.FunctionDef]]:
    bindings: dict[str, list[ast.FunctionDef]] = {}
    for node in ast.parse(source).body:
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
                bindings.setdefault(decorator.args[0].value, []).append(node)
    return bindings


def _argument_contract(
    function: ast.FunctionDef,
) -> tuple[list[str], dict[str, object], dict[str, str]]:
    names = [argument.arg for argument in function.args.args]
    default_names = names[len(names) - len(function.args.defaults) :]
    defaults = {
        name: ast.literal_eval(default)
        for name, default in zip(
            default_names,
            function.args.defaults,
            strict=True,
        )
    }
    annotations = {
        argument.arg: ast.unparse(argument.annotation)
        for argument in function.args.args
        if argument.annotation is not None
    }
    return names, defaults, annotations




def _assert_fetch_rejected(*args, **kwargs) -> None:
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
        main.safe_http, "open_url"
    ) as open_url:
        with pytest.raises(ValueError):
            main.fetch(*args, **kwargs)
    require.assert_not_called()
    open_url.assert_not_called()
















def _assert_download_rejected(output) -> None:
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
        main.safe_http, "open_url"
    ) as open_url:
        with pytest.raises(ValueError):
            main.download(URL, output)
    require.assert_not_called()
    open_url.assert_not_called()


























def _run_download(response: _Response, destination: pathlib.Path):
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
        main.safe_http,
        "open_url",
        return_value=(response, URL, []),
    ):
        try:
            return main.download(URL, os.fspath(destination))
        finally:
            require.assert_called_once_with(
                "fs.write",
                path=os.path.realpath(destination),
            )


def _assert_only_destination(
    directory: pathlib.Path,
    destination: pathlib.Path,
) -> None:
    assert set(directory.iterdir()) == {destination}






















def test_manifest_is_valid_json():
    import json, pathlib
    p = pathlib.Path(__file__).with_name("app.json")
    if p.is_file():
        assert "id" in json.loads(p.read_text(encoding="utf-8"))
