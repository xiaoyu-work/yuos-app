"""Tests for the pkg App's catalog clients and argument handling."""

from contextlib import contextmanager
import json
import os
import pathlib
import sys
import unittest
from unittest import mock

import pytest

from yuos_sdk import mcp
from test_support import authenticated_mcp_params, load_local_module

APP_DIR = pathlib.Path(__file__).parent
main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_pkg_main",
    clear_modules=(),
)
DEFAULT_SEARCH_LIMIT = main.DEFAULT_SEARCH_LIMIT
MAX_SEARCH_LIMIT = main.MAX_SEARCH_LIMIT
_parse_search_args = main._parse_search_args
_valid_package_name = main._valid_package_name
cmd_need = main.cmd_need
cmd_search = main.cmd_search
cmd_show = main.cmd_show
run = main.run


@contextmanager
def _allow_policy():
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require", lambda *a, **kw: None):
        yield


def _fake_completed(stdout="", stderr="", returncode=0):
    return mock.Mock(stdout=stdout, stderr=stderr, returncode=returncode)


# ---------------------------------------------------------------------------
# _parse_search_args
# ---------------------------------------------------------------------------

class ParseSearchArgsTests(unittest.TestCase):
    def test_defaults_to_default_limit(self):
        query, limit = _parse_search_args(["image", "converter"])
        self.assertEqual(query, "image converter")
        self.assertEqual(limit, DEFAULT_SEARCH_LIMIT)

    def test_flag_limit_separate_value(self):
        query, limit = _parse_search_args(["pdf", "--limit", "5"])
        self.assertEqual(query, "pdf")
        self.assertEqual(limit, 5)

    def test_delimited_limit_token_is_query_text(self):
        query, limit = _parse_search_args(["--", "--limit"])
        self.assertEqual(query, "--limit")
        self.assertEqual(limit, DEFAULT_SEARCH_LIMIT)

    def test_short_limit_token_is_query_text(self):
        query, limit = _parse_search_args(["-n", "3", "json"])
        self.assertEqual(query, "-n 3 json")
        self.assertEqual(limit, DEFAULT_SEARCH_LIMIT)

    def test_flag_limit_equals(self):
        query, limit = _parse_search_args(["--limit=7", "csv"])
        self.assertEqual(query, "csv")
        self.assertEqual(limit, 7)

    def test_limit_capped_at_max(self):
        _, limit = _parse_search_args(["foo", "--limit", str(MAX_SEARCH_LIMIT * 10)])
        self.assertEqual(limit, MAX_SEARCH_LIMIT)

    def test_non_positive_limit_rejected(self):
        with self.assertRaises(ValueError):
            _parse_search_args(["foo", "--limit", "0"])

    def test_non_integer_limit_rejected(self):
        with self.assertRaises(ValueError):
            _parse_search_args(["foo", "--limit", "many"])

    def test_missing_limit_value_rejected(self):
        with self.assertRaises(ValueError):
            _parse_search_args(["foo", "--limit"])


class PackageInstallTests(unittest.TestCase):
    def test_package_name_validation_rejects_options(self):
        self.assertTrue(_valid_package_name("python3-venv"))
        self.assertTrue(_valid_package_name("curl:amd64"))
        self.assertFalse(_valid_package_name("-oDpkg::Pre-Invoke::=id"))
        self.assertFalse(_valid_package_name("../curl"))

    def test_need_rejects_invalid_package_before_policy_check(self):
        with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require:
            result = cmd_need(["-oDpkg::Pre-Invoke::=id"])
        self.assertIn("error", result)
        require.assert_not_called()

    def test_update_requires_wild_package_permission(self):
        with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
            main.subprocess, "run", return_value=_fake_completed()
        ):
            main.run("update", [])
        require.assert_called_once_with("sys.package", wild=True)


# ---------------------------------------------------------------------------
# cmd_search
# ---------------------------------------------------------------------------

class CmdSearchTests(unittest.TestCase):
    def test_empty_args_returns_error(self):
        result = cmd_search([])
        self.assertIn("error", result)

    def test_only_flag_no_query_returns_error(self):
        with _allow_policy():
            result = cmd_search(["--limit", "5"])
        self.assertIn("error", result)


# ---------------------------------------------------------------------------
# cmd_show
# ---------------------------------------------------------------------------

class CmdShowTests(unittest.TestCase):
    def test_empty_args(self):
        result = cmd_show([])
        self.assertIn("error", result)


# ---------------------------------------------------------------------------
# run() dispatcher
# ---------------------------------------------------------------------------

class RunDispatcherTests(unittest.TestCase):
    def test_unknown_command(self):
        result = run("flarp", [])
        self.assertIn("error", result)


@pytest.mark.parametrize(("command", "arguments", "handler", "positionals"), [
    ("need", {"packages": ["curl", "git"]}, "cmd_need", ["curl", "git"]),
    ("has", {"name": "curl"}, "cmd_has", ["curl"]),
    ("list", {}, "cmd_list", []),
    ("search", {"query": ["text", "editor"], "limit": 3}, "cmd_search", ["text", "editor"]),
    ("show", {"name": "curl"}, "cmd_show", ["curl"]),
    ("remove", {"package": "curl"}, "_single_package_action", ["curl"]),
    ("purge", {"package": "curl"}, "_single_package_action", ["curl"]),
    ("upgrade", {"package": "curl"}, "_single_package_action", ["curl"]),
    ("hold", {"package": "curl"}, "_single_package_action", ["curl"]),
    ("unhold", {"package": "curl"}, "_single_package_action", ["curl"]),
    ("install-version", {"package": "curl", "version": "1.2-3"},
     "cmd_install_version", ["curl", "1.2-3"]),
    ("update", {}, "cmd_update", []),
    ("upgrade-all", {}, "cmd_upgrade_all", []),
])
def test_relocated_server_dispatches_all_manifest_operations(
    command, arguments, handler, positionals
):
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {"YUOS_APP_MANIFEST": str(APP_DIR / "app.json")}
    ), mock.patch.object(mcp.App, "serve", autospec=True) as serve:
        load_local_module(APP_DIR / "server.py", "yuos_test_pkg_server")
    app = serve.call_args.args[0]
    manifest = json.loads((APP_DIR / "app.json").read_text(encoding="utf-8"))
    listed = app._handle_request("tools/list", {}, True)
    assert {tool["name"] for tool in listed["tools"]} == {
        f"pkg.{operation}" for operation in manifest["operations"]
    }
    with mock.patch.object(main, handler, return_value={"operation": command}) as target:
        result = app._handle_request(
            "tools/call",
            authenticated_mcp_params({"name": f"pkg.{command}", "arguments": arguments}),
            True,
        )
    assert result["structuredContent"] == {"operation": command}
    target.assert_called_once()
    if handler == "_single_package_action":
        target.assert_called_once_with(command, positionals)
    elif command == "search":
        assert _parse_search_args(target.call_args.args[0]) == ("text editor", 3)
    else:
        target.assert_called_once_with(positionals)


if __name__ == "__main__":
    unittest.main()
