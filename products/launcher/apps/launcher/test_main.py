import ast
import inspect
import json
import os
import pathlib
import re
import sys
from unittest import mock

import pytest

from test_support import authenticated_mcp_params, load_local_module


APP_DIR = pathlib.Path(__file__).parent
MANIFEST_PATH = APP_DIR / "app.json"
SERVER_PATH = APP_DIR / "server.py"
APP_ID = "com.example.Editor"
TOOL_NAMES = [
    "launcher.list",
    "launcher.find",
    "launcher.open",
    "launcher.recent",
    "launcher.is-running",
]

main = load_local_module(
    APP_DIR / "main.py",
    "yuos_test_launcher_main",
    clear_modules=(),
)


@pytest.fixture(params=["direct", "mcp"])
def dispatch(request):
    with mock.patch.dict(sys.modules, {"main": main}), mock.patch.dict(
        os.environ, {"YUOS_APP_MANIFEST": str(MANIFEST_PATH)},
    ):
        server = load_local_module(SERVER_PATH, "yuos_test_launcher_server")
        listed = server.app._handle_request("tools/list", {}, True)
        assert {tool["name"] for tool in listed["tools"]} == set(TOOL_NAMES)

        def call(command, *args, **kwargs):
            function = {
                "list": main.list_apps, "find": main.find, "open": main.open_app,
                "recent": main.recent, "is-running": main.is_running,
            }[command]
            if request.param == "direct":
                return function(*args, **kwargs)
            arguments = inspect.signature(function).bind(*args, **kwargs).arguments
            response = server.app._handle_request(
                "tools/call",
                authenticated_mcp_params({
                    "name": f"launcher.{command}", "arguments": arguments,
                }),
                True,
            )
            return response["structuredContent"]

        yield call


def _server_bindings() -> dict[str, ast.FunctionDef]:
    bindings: dict[str, ast.FunctionDef] = {}
    tree = ast.parse(SERVER_PATH.read_text(encoding="utf-8"))
    for node in tree.body:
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


def _read_need(value: str) -> dict[str, object]:
    return {
        "verb": "fs.read",
        "scope": {
            "kind": "fixed",
            "scope": {"kind": "path", "value": value},
        },
        "why": {
            "en": {
                "/usr/share/applications/**": "Read `.desktop` entries shipped by system packages.",
                "/usr/local/share/applications/**": "Read `.desktop` entries installed locally as admin.",
                "~/.local/share/applications/**": "Read `.desktop` entries installed in your home directory.",
            }[value]
        },
    }


def _entry(**values: object) -> dict[str, object]:
    entry: dict[str, object] = {
        "app_id": APP_ID,
        "name": "Editor",
        "generic_name": "",
        "comment": "",
        "keywords": "",
        "exec_binary": "editor",
        "path": "/usr/share/applications/com.example.Editor.desktop",
    }
    entry.update(values)
    return entry




def test_desktop_file_parsing_and_locale_resolution(tmp_path: pathlib.Path) -> None:
    path = tmp_path / "editor.desktop"
    path.write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=Editor\n"
        "Name[zh_CN]=编辑器\n"
        "Exec=/usr/bin/editor %F\n"
        "[Desktop Action extra]\n"
        "Name=Ignored\n",
        encoding="utf-8",
    )
    entries = main._parse_desktop_file(str(path))
    assert entries is not None
    assert entries["Name"] == "Editor"
    assert main._localized(entries, "Name", ["zh_CN", "zh"]) == "编辑器"
    assert main._exec_binary(entries) == "editor"


def test_non_application_and_missing_desktop_entries_are_skipped(
    tmp_path: pathlib.Path,
) -> None:
    path = tmp_path / "link.desktop"
    path.write_text(
        "[Desktop Entry]\nType=Link\nName=Docs\nURL=https://example.test\n",
        encoding="utf-8",
    )
    assert main._parse_desktop_file(str(path)) is None
    assert main._parse_desktop_file(str(tmp_path / "missing.desktop")) is None


def test_visibility_and_fuzzy_scoring_are_preserved() -> None:
    assert not main._passes_visibility({"Hidden": "true"}, set(), False, False)
    assert main._passes_visibility({"Hidden": "true"}, set(), True, True)
    assert not main._passes_visibility({"NoDisplay": "true"}, set(), False, False)
    assert main._passes_visibility(
        {"OnlyShowIn": "COSMIC;GNOME;"},
        {"COSMIC"},
        False,
        False,
    )
    assert not main._passes_visibility(
        {"NotShowIn": "GNOME;"},
        {"GNOME"},
        False,
        False,
    )
    exact = _entry(name="Files")
    partial = _entry(name="File Manager")
    assert main._score("Files", exact) > main._score("Files", partial)
    assert main._score("manager", _entry(keywords="file;manager;")) > 0
    assert main._score("calculator", _entry(name="Firefox")) == 0


def test_user_desktop_entry_shadows_system_entry(
    tmp_path: pathlib.Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    system = tmp_path / "system"
    user = tmp_path / "user"
    (system / "applications").mkdir(parents=True)
    (user / "applications").mkdir(parents=True)
    (system / "applications" / f"{APP_ID}.desktop").write_text(
        "[Desktop Entry]\nName=System Editor\nExec=system-editor\n",
        encoding="utf-8",
    )
    (user / "applications" / f"{APP_ID}.desktop").write_text(
        "[Desktop Entry]\nName=User Editor\nExec=user-editor\n",
        encoding="utf-8",
    )
    monkeypatch.setenv("XDG_DATA_HOME", str(user))
    monkeypatch.setenv("XDG_DATA_DIRS", str(system))
    monkeypatch.setenv("XDG_CURRENT_DESKTOP", "Hyprland:X-YuOS")
    monkeypatch.setenv("LANG", "C")
    apps = main._scan_apps(gate=False)
    assert apps[APP_ID]["name"] == "User Editor"
    assert apps[APP_ID]["exec_binary"] == "user-editor"


def test_owner_home_and_yuos_default_drive_user_app_discovery(
    tmp_path: pathlib.Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    owner_home = tmp_path / "owner"
    applications = owner_home / ".local" / "share" / "applications"
    applications.mkdir(parents=True)
    (applications / f"{APP_ID}.desktop").write_text(
        "[Desktop Entry]\n"
        "Name=Editor\n"
        "Exec=editor\n"
        "OnlyShowIn=X-YuOS;\n",
        encoding="utf-8",
    )
    monkeypatch.delenv("XDG_DATA_HOME", raising=False)
    monkeypatch.delenv("XDG_CURRENT_DESKTOP", raising=False)
    monkeypatch.setenv("YUOS_OWNER_HOME", str(owner_home))
    monkeypatch.setenv("XDG_DATA_DIRS", str(tmp_path / "system"))
    monkeypatch.setenv("LANG", "C")

    apps = main._scan_apps(gate=False)

    assert apps[APP_ID]["name"] == "Editor"
    assert apps[APP_ID]["exec_binary"] == "editor"






def test_list_preserves_hidden_implies_no_display(dispatch) -> None:
    with mock.patch.object(main, "_scan_apps", return_value={}) as scan:
        assert dispatch("list", include_hidden=True) == {"count": 0, "apps": []}
    scan.assert_called_once_with(include_hidden=True, include_no_display=True)


def test_find_accepts_one_query_without_legacy_joining(dispatch) -> None:
    with mock.patch.object(main, "_scan_apps", return_value={APP_ID: _entry()}):
        result = dispatch("find", "example editor", 10)
    assert result["query"] == "example editor"
    assert result["count"] == 1


@pytest.fixture
def recent_state(
    tmp_path: pathlib.Path,
    monkeypatch: pytest.MonkeyPatch,
) -> pathlib.Path:
    launcher_dir = tmp_path / "launcher"
    recent_path = launcher_dir / "recent.jsonl"
    monkeypatch.setattr(main, "LAUNCHER_DIR", str(launcher_dir))
    monkeypatch.setattr(main, "RECENT_PATH", str(recent_path))
    return recent_path


def test_recent_state_is_locked_atomic_and_deduplicated(
    recent_state: pathlib.Path,
    dispatch,
) -> None:
    with mock.patch.object(
        main,
        "atomic_write_bytes",
        wraps=main.atomic_write_bytes,
    ) as atomic_write:
        main._append_recent({"ts": "t1", "app_id": "a", "name": "A"})
        main._append_recent({"ts": "t2", "app_id": "b", "name": "B"})
        main._append_recent({"ts": "t3", "app_id": "a", "name": "A"})
    assert atomic_write.call_count == 3
    assert recent_state.is_file()
    recent = dispatch("recent", 10)["recent"]
    assert [record["app_id"] for record in recent] == ["a", "b"]
    assert recent[0]["last_launched_at"] == "t3"
    assert recent[0]["count"] == 2
    assert dispatch("recent", 0) == {"recent": []}


def test_missing_recent_state_is_empty(recent_state: pathlib.Path) -> None:
    assert not recent_state.exists()
    assert main._read_recent(10) == []


@pytest.mark.parametrize(
    "content",
    [
        "not json\n",
        "[]\n",
        json.dumps({"ts": "t1", "name": "Missing AppID"}) + "\n",
        json.dumps({"ts": 1, "app_id": "a", "name": "A"}) + "\n",
    ],
)
def test_corrupt_recent_state_fails_explicitly(
    recent_state: pathlib.Path,
    content: str,
) -> None:
    recent_state.parent.mkdir(parents=True, exist_ok=True)
    recent_state.write_text(content, encoding="utf-8")
    with pytest.raises(ValueError, match="recent state is corrupt"):
        main._read_recent(10)
    with pytest.raises(ValueError, match="recent state is corrupt"):
        main._append_recent({"ts": "t2", "app_id": "b", "name": "B"})


def test_is_running_uses_exact_process_capability(dispatch) -> None:
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
        main, "_find_entry", return_value=_entry(exec_binary="editor")
    ), mock.patch.object(main, "_pids_matching", return_value=[10, 20]) as pids:
        result = dispatch("is-running", APP_ID)
    require.assert_called_once_with("proc.observe", wild=True)
    pids.assert_called_once_with("editor")
    assert result == {
        "app_id": APP_ID,
        "exec_binary": "editor",
        "running": True,
        "pids": [10, 20],
    }
