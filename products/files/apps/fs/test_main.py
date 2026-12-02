"""Typed filesystem behavior, authority and manifest-bound MCP regressions."""

import base64
import json
import os
from pathlib import Path
import subprocess
import sys
from decimal import Decimal
from unittest import mock

import pytest

from yuos_sdk.generated import encode_wire_json
from yuos_sdk.mcp import MAX_LINE_BYTES
from test_support import authenticated_mcp_params, load_local_module


main = load_local_module(
    Path(__file__).with_name("main.py"),
    "yuos_test_fs_main",
    clear_modules=(),
)
plans = load_local_module(
    Path(__file__).with_name("file_plans.py"), "yuos_test_fs_plans_for_main"
)
MANIFEST = json.loads(Path(__file__).with_name("app.json").read_text())
REAL_SNAPSHOT = main.snapshot.snapshot


@pytest.fixture(autouse=True)
def authority():
    with mock.patch.object(getattr(main, "policy", mock.MagicMock()), "require") as require, mock.patch.object(
        main.snapshot, "snapshot"
    ) as snapshot, mock.patch.object(main.snapshot, "snapshot_pair") as pair:
        yield require, snapshot, pair


@pytest.fixture
def file(tmp_path):
    path = tmp_path / "file.txt"
    path.write_bytes(b"hello world")
    return str(path)


@pytest.fixture
def server(monkeypatch):
    monkeypatch.setenv("YUOS_APP_MANIFEST", str(Path(__file__).with_name("app.json")))
    with mock.patch.dict(sys.modules, {"main": main, "file_plans": plans}):
        return load_local_module(
            Path(__file__).with_name("server.py"), "yuos_test_fs_server"
        )


def call(server, name, arguments):
    return server.app._handle_request(
        "tools/call",
        authenticated_mcp_params({"name": f"fs.{name}", "arguments": arguments}),
        True,
    )

def test_mcp_write_publishes_a_reported_file_reference_without_a_second_write(file, server):
    with mock.patch.object(server.events, "publish", return_value={"accepted": True}) as publish:
        result = call(server, "write", {"path": file, "content": "changed by the App"})
    assert Path(file).read_text() == "changed by the App"
    assert publish.call_args.args[0] == "file.changed"
    reference = publish.call_args.kwargs["payload"]["object"]
    assert reference.startswith("app://fs/file?id=")
    assert result["structuredContent"]["artifacts"] == [reference]


@pytest.mark.parametrize("reader", [main.read, main.read_bytes])
@pytest.mark.parametrize(
    ("offset", "limit", "expected", "truncated"),
    [(0, 20, b"hello world", False), (6, 20, b"world", False),
     (2, 4, b"llo ", True), (50, 4, b"", False)],
)
def test_bounded_reads(file, reader, offset, limit, expected, truncated):
    result = reader(file, offset=offset, limit=limit)
    content = (
        base64.b64decode(result["base64"])
        if reader == main.read_bytes else result["content"].encode()
    )
    assert content == expected
    assert result.get("truncated", False) is truncated
    if reader == main.read_bytes:
        assert result["offset"] == offset
        assert result["bytes_returned"] == len(expected)
        assert result["total_size"] == 11


@pytest.mark.parametrize("reader,cap", [
    (main.read, main.MAX_READ_BYTES),
    (main.read_bytes, main.MAX_READ_BYTES_BINARY),
])
@pytest.mark.parametrize("extra", [0, 500])
def test_read_hard_caps(tmp_path, reader, cap, extra):
    path = tmp_path / "large"
    path.write_bytes(b"x" * (cap + extra))
    result = reader(str(path), limit=cap + 50000)
    content = base64.b64decode(result["base64"]) if "base64" in result else result["content"]
    assert len(content) == cap
    assert result.get("truncated", False) is bool(extra)
    if extra:
        assert result["total_size"] == cap + extra


@pytest.mark.parametrize("data,expected", [
    (b"one\r\ntwo\rthree\nfour", ["one\n", "two\n", "three\n", "four"]),
    (b"a\nb\n", ["a\n", "b\n"]),
    (b"", []),
])
def test_line_ranges_count_entire_file(tmp_path, data, expected):
    path = tmp_path / "lines"
    path.write_bytes(data)
    result = main.read(str(path), start=2, end=3)
    assert result["content"] == "".join(expected[1:3])
    assert result["total_lines"] == len(expected)
    assert result["lines_returned"] == len(expected[1:3])
    assert result["start_line"] == 2
    assert result["end_line"] == 3
    assert main.read(str(path), start=2)["end_line"] == len(expected)


def test_line_cap_is_utf8_bytes_and_handles_huge_lines(tmp_path, monkeypatch):
    monkeypatch.setattr(main, "MAX_LINE_RANGE_BYTES", 7)
    path = tmp_path / "lines"
    path.write_text("é" * 100_000 + "\nlast\n", encoding="utf-8")
    result = main.read(str(path), start=1)
    assert result["content"] == "ééé"
    assert len(result["content"].encode()) <= 7
    assert result["truncated"]
    assert result["total_lines"] == 2
    assert result["lines_returned"] == 1


def test_line_range_after_huge_skipped_line(tmp_path):
    path = tmp_path / "lines"
    path.write_text("a" * 150_000 + "\nlast")
    result = main.read(str(path), start=2)
    assert result["content"] == "last"
    assert result["total_lines"] == 2
    assert result["lines_returned"] == 1








@pytest.mark.parametrize("handler", [main.read, main.read_bytes, main.rm, main.stat, main.ls])
def test_missing_paths_raise(tmp_path, handler):
    with pytest.raises(FileNotFoundError):
        handler(str(tmp_path / "missing"))


@pytest.mark.parametrize("handler", [main.read, main.read_bytes])
def test_directory_reads_fail(tmp_path, handler):
    with pytest.raises(ValueError, match="regular file"):
        handler(str(tmp_path))
















@pytest.mark.parametrize("handler", [main.rename, main.move, main.copy])
def test_transfer_refuses_missing_source_or_existing_destination(file, tmp_path, handler):
    with pytest.raises(FileNotFoundError):
        handler(str(tmp_path / "missing"), str(tmp_path / "out"))
    dst = tmp_path / "existing"
    dst.write_text("preserve")
    with pytest.raises(FileExistsError):
        handler(file, str(dst))
    assert dst.read_text() == "preserve"
    assert Path(file).exists()


def test_copy_tree(tmp_path):
    src = tmp_path / "src"
    (src / "nested").mkdir(parents=True)
    (src / "nested" / "file").write_text("content")
    dst = tmp_path / "dst"
    assert main.copy(str(src), str(dst))["kind"] == "dir"
    assert (dst / "nested" / "file").read_text() == "content"












def test_fifo_reads_and_tree_copies_do_not_block(tmp_path):
    path = tmp_path / "fifo"
    path.touch()
    fifo_stat = mock.Mock(st_mode=main.file_stat.S_IFIFO)
    with mock.patch.object(main.os, "fstat", return_value=fifo_stat), mock.patch.object(
        main, "_open_nofollow", wraps=main._open_nofollow
    ) as opened:
        for reader in (main.read, main.read_bytes):
            with pytest.raises(ValueError, match="regular file"):
                reader(str(path))
        assert all(call.args[1] & os.O_NONBLOCK for call in opened.call_args_list)
    src = tmp_path / "src"
    src.mkdir()
    (src / "fifo").touch()
    with mock.patch.object(main.os, "lstat", return_value=fifo_stat):
        with pytest.raises(ValueError, match="special files"):
            main._check_tree(str(src))






@pytest.mark.parametrize("payload", ["{", "[]", '{"file.txt": []}', '{"file.txt": {"tags": "bad"}}'])
def test_corrupt_sidecars_are_not_silently_overwritten(file, payload):
    sidecar = Path(file).with_name(main.META_FILENAME)
    sidecar.write_text(payload)
    for action in (lambda: main.tag(file, ["new"]), lambda: main.stat(file)):
        with pytest.raises(ValueError):
            action()
    assert sidecar.read_text() == payload


def test_sidecar_symlinks_are_rejected(file, tmp_path):
    secret = tmp_path / "secret"
    secret.write_text('{"secret": {}}')
    Path(file).with_name(main.META_FILENAME).symlink_to(secret)
    with pytest.raises(ValueError, match="symlink"):
        main.tag(file, ["new"])
    with pytest.raises(ValueError, match="symlink"):
        main.stat(file)
    assert secret.read_text() == '{"secret": {}}'


def test_sidecar_permission_errors_raise(file):
    with mock.patch.object(main, "_open_file", side_effect=PermissionError("denied")):
        with pytest.raises(PermissionError):
            main.tag(file, ["new"])
        with pytest.raises(PermissionError):
            main.stat(file)


def test_stat_directory_and_missing_sidecar(file, tmp_path):
    assert "tags" not in main.stat(file)
    assert main.stat(str(tmp_path))["is_dir"]
    with pytest.raises(ValueError, match="regular file"):
        main.tag(str(tmp_path), ["new"])




@pytest.mark.parametrize("error", [FileNotFoundError("rg"), subprocess.TimeoutExpired("rg", 30)])
def test_search_dependency_failures_raise(tmp_path, error):
    with mock.patch.object(main.subprocess, "run", side_effect=error):
        with pytest.raises(type(error)):
            main.search("needle", str(tmp_path))


def test_search_recurses_contents_and_filenames_without_following_links(tmp_path):
    nested = tmp_path / "nested"
    nested.mkdir()
    content = nested / "content.txt"
    content.write_text("first\nneedle in content\n")
    filename = nested / "needle.txt"
    filename.write_text("different text")
    (nested / "needle-link").symlink_to(content)
    result = main.search("needle", str(tmp_path))
    matches = {item["path"]: item for item in result["matches"]}
    assert matches[str(content)]["line"] == 2
    assert matches[str(content)]["text"] == "needle in content"
    assert matches[str(filename)]["line"] == 0
    assert matches[str(nested / "needle-link")]["line"] == 0




@pytest.mark.parametrize("returncode,stdout", [(2, ""), (0, "not json")])
def test_search_bad_exit_or_output_raises(tmp_path, returncode, stdout):
    with mock.patch.object(main.subprocess, "run", return_value=subprocess.CompletedProcess(
        [], returncode, stdout, "invalid expression"
    )):
        with pytest.raises((RuntimeError, ValueError)):
            main.search("[", str(tmp_path))








def test_recent_walk_errors_raise(tmp_path, monkeypatch):
    monkeypatch.setattr(main, "WORKSPACE", str(tmp_path / "missing"))
    with pytest.raises(FileNotFoundError):
        main.recent()


def test_mcp_manifest_contract_and_defaults(server, tmp_path, monkeypatch):
    tools = MANIFEST["mcp"]["tools"]
    assert len(tools) == 18
    assert {tool["name"] for tool in tools} == {
        f"fs.{name}" for name in (
            "ls", "read", "write", "rm", "mkdir", "stat", "search", "tag",
            "recent", "rename", "move", "copy", "read_bytes", "write_bytes",
            "plan_write", "plan_show", "plan_apply", "plan_prune",
        )
    }
    assert MANIFEST["mcp"]["access"] == {"system_agent": True}
    assert "operations" not in MANIFEST
    assert not hasattr(main, "run")
    assert all("binding" in arg for tool in tools for arg in tool["args"])
    listed = server.app._handle_request("tools/list", {}, True)["tools"]
    assert {tool["name"] for tool in listed} == {tool["name"] for tool in tools}
    for tool in listed:
        assert "binding" not in json.dumps(tool["inputSchema"])
    monkeypatch.chdir(tmp_path)
    assert call(server, "ls", {})["structuredContent"] == {"path": str(tmp_path), "files": []}
    with mock.patch.object(main, "search", return_value={}) as search:
        call(server, "search", {"query": "needle"})
    search.assert_called_once_with("needle", "/workspace")
    with mock.patch.object(main, "recent", return_value={}) as recent:
        call(server, "recent", {})
    recent.assert_called_once_with(10)




def test_mcp_integer_wire_values_are_normalized(server, file):
    result = call(server, "read", {"path": file, "offset": Decimal("1"), "limit": Decimal("3")})
    assert result["structuredContent"]["content"] == "ell"


@pytest.mark.parametrize("name,kwargs,data", [
    ("read", {}, b"\xff" * (main.MAX_READ_BYTES + 1)),
    ("read", {"start": 1}, b"\0" * (main.MAX_LINE_RANGE_BYTES + 1)),
    ("read_bytes", {}, b"x" * (main.MAX_READ_BYTES_BINARY + 1)),
])
def test_maximum_reads_fit_mcp_and_host_frames(server, tmp_path, name, kwargs, data):
    path = tmp_path / "large"
    path.write_bytes(data)
    result = call(server, name, {"path": str(path), **kwargs})
    assert result["structuredContent"]["truncated"]
    frame = {"jsonrpc": "2.0", "id": 1, "result": result}
    assert len(encode_wire_json(frame).encode()) < MAX_LINE_BYTES
    # Core's CallToolResult projects content/isError into the Host envelope.
    host_result = {"content": result["content"], "isError": result["isError"]}
    assert len(encode_wire_json({"result": host_result}).encode()) < 8 * 1024 * 1024


def test_mcp_snapshots_use_each_authenticated_session(server, file, tmp_path, monkeypatch):
    data = tmp_path / "data"
    monkeypatch.setenv("YUOS_DATA_DIR", str(data))
    monkeypatch.setenv("YUOS_SESSION", "stale-service-session")
    monkeypatch.setenv("YUOS_SNAPSHOT", "1")
    monkeypatch.setattr(main.snapshot, "snapshot", REAL_SNAPSHOT)
    for session_id, before, after in [
        ("first-session", "hello world", "first"),
        ("second-session", "first", "second"),
    ]:
        params = authenticated_mcp_params({
            "name": "fs.write", "arguments": {"path": file, "content": after}
        })
        params["_meta"]["yuos.dev/call-context"]["session_id"] = session_id
        result = server.app._handle_request("tools/call", params, True)
        assert not result.get("isError", False)
        entries = list(main.snapshot.iter_entries(session_id))
        assert len(entries) == 1
        assert entries[0]["path"] == file
        assert Path(entries[0]["_dir"], "blob").read_text() == before
    assert not (data / "trash" / "stale-service-session").exists()
    params["_meta"]["yuos.dev/call-context"].pop("session_id")
    params["arguments"]["content"] = "no session"
    result = server.app._handle_request("tools/call", params, True)
    assert not result.get("isError", False)
    assert len(list(main.snapshot.iter_entries("second-session"))) == 1
    assert not (data / "trash" / "stale-service-session").exists()




