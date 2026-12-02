"""Staged Summarize contracts through public MCP and synthetic OS wire peers."""

import json
import os
from pathlib import Path
from types import SimpleNamespace
import sys
import textwrap

import pytest

from test_support import authenticated_mcp_params, load_local_module, mcp_process, stage_platform_python


ROOT = Path(__file__).resolve().parents[4]
SUMMARY = "- First\n- Second\n- Third"


def _ok(data):
    return {"ok": True, "wire_version": 1, "data": data}


def _denied(code, detail=None):
    response = {
        "ok": False, "wire_version": 1,
        "code": code, "error": "synthetic refusal",
    }
    if detail is not None:
        response["detail"] = detail
    return response


@pytest.fixture(params=["original", "private-module", "declared-entrypoint"])
def client(tmp_path, request):
    stage = load_local_module(ROOT / "tools/stage.py", "yuos_summary_test_stage")
    assert stage.stage("ai-helpers", tmp_path / "stage", kind="capability") == ["summarize"]
    python = tmp_path / "stage/usr/lib/yuos/python"
    stage_platform_python(python)
    app = tmp_path / "stage/usr/lib/yuos/apps/summarize"
    manifest = json.loads((app / "app.json").read_text())
    if request.param == "private-module":
        (app / "main.py").rename(app / "summary_client.py")
        entry = app / manifest["mcp"]["entry"]
        entry.write_text(entry.read_text().replace("from main import ", "from summary_client import "))
    elif request.param == "declared-entrypoint":
        (app / manifest["mcp"]["entry"]).rename(app / "summary_mcp.py")
        manifest["mcp"]["entry"] = "summary_mcp.py"
        (app / "app.json").write_text(json.dumps(manifest))
    responses = {
        "policy": _ok({"decision": "allow"}),
        "ai": _ok({
            "text": SUMMARY, "model": "fixture-model", "provider": "fixture-provider",
            "verb": "ai.chat.untrusted",
            "usage": {"input_tokens": 10, "output_tokens": 20, "units": 30},
            "budget": {"period": "2026-09", "units_used": 40, "units_cap": 100000},
            "review": {"safety": "strict", "prompt_redacted": True},
        }),
        "memory": _ok({"row_id": 7, "session_id": "app:summarize", "indexed_semantic": False}),
    }
    settings = tmp_path / "responses.json"
    settings.write_text(json.dumps(responses))
    log = tmp_path / "wire.jsonl"
    private = tmp_path / "private-inputs"
    private.mkdir(mode=0o700)
    data = tmp_path / "owner-data/apps/summarize"
    data.mkdir(parents=True, mode=0o700)
    neighbours = [
        tmp_path / "owner-data/apps/kv/kv.json",
        tmp_path / "owner-data/apps/db/db/existing.db",
        tmp_path / "owner-data/agent/memory.db",
        tmp_path / "other-owner/agent/memory.db",
    ]
    for neighbour in neighbours:
        neighbour.parent.mkdir(parents=True, exist_ok=True)
        neighbour.write_bytes(b"unrelated synthetic state")
    peer = tmp_path / "yu"
    peer.write_text(f"#!{sys.executable}\n" + textwrap.dedent("""\
        import json, os, sys
        from pathlib import Path
        assert sys.argv[1] == "--wire=1", sys.argv
        assert os.environ["YUOS_APP_ID"] == "summarize"
        assert os.environ["YUOS_SESSION"] == "summary-fixture"
        args = sys.argv[2:]
        record = {"app": os.environ["YUOS_APP_ID"], "session": os.environ["YUOS_SESSION"]}
        if args[:2] == ["__policy", "check"]:
            assert args[2:] == ["ai.chat.untrusted", "--wild"], args
            kind = "policy"
        elif args[:2] == ["ai", "chat"]:
            kind = "ai"
            options = dict(zip(args[2::2], args[3::2], strict=True))
            assert set(options) == {"--app", "--origin", "--prompt-file", "--system-file", "--max-units"}
            assert options["--app"] == "summarize"
            assert options["--origin"] == "external-content"
            assert options["--max-units"] == "4000"
            for label in ["prompt", "system"]:
                path = Path(options["--" + label + "-file"])
                assert path.is_relative_to(os.environ["TMPDIR"]), path
                assert path.stat().st_mode & 0o777 == 0o600
                assert path.parent.stat().st_mode & 0o777 == 0o700
                record[label] = path.read_text(encoding="utf-8")
                record[label + "_path"] = str(path)
        elif args[:2] == ["__memory", "remember"]:
            kind = "memory"
            assert len(args) == 4 and args[2] == "--json", args
            record["entry"] = json.loads(args[3])
            assert record["entry"]["source"] == "summarize"
        else:
            raise AssertionError(args)
        record["kind"] = kind
        with open(os.environ["TEST_WIRE_LOG"], "a") as output:
            output.write(json.dumps(record) + "\\n")
        response = json.loads(Path(os.environ["TEST_RESPONSES"]).read_text())[kind]
        print(json.dumps(response))
        sys.exit(0 if response["ok"] else 1)
    """))
    peer.chmod(0o755)
    with mcp_process(app, env={
        "PATH": os.defpath, "PYTHONPATH": str(python), "YUOS_KERNEL_BIN": str(peer),
        "YUOS_DATA_DIR": str(data), "YUOS_SESSION": "summary-fixture", "TMPDIR": str(private),
        "TEST_WIRE_LOG": str(log), "TEST_RESPONSES": str(settings),
    }) as rpc:
        def call(arguments):
            return rpc("tools/call", authenticated_mcp_params({
                "name": "summarize.run", "arguments": arguments,
            }))

        yield SimpleNamespace(rpc=rpc, call=call, settings=settings, responses=responses,
                              log=log, private=private, data=data, manifest=manifest)
    assert not list(private.iterdir())
    assert not list(data.iterdir())
    assert all(path.read_bytes() == b"unrelated synthetic state" for path in neighbours)


def _records(client):
    return [json.loads(line) for line in client.log.read_text().splitlines()]






@pytest.mark.parametrize("arguments", [
    {}, {"text": None}, {"text": 42}, {"text": ""}, {"text": " \n\t "},
    {"text": "input", "path": "/not-read"},
    {"text": "input", "origin": "trusted"},
    {"text": "input", "model": "caller-model"},
    {"text": "input", "max_units": 999999},
    {"text": "input", "app_id": "other-app"},
    {"text": "input", "session_id": "forged"},
])
def test_invalid_or_authority_shaped_arguments_fail_before_wire_calls(client, arguments):
    result = client.call(arguments)
    assert result["isError"] is True
    assert not client.log.exists()


@pytest.mark.parametrize("length", [199, 200, 201, 1000])
def test_summary_memory_bound_counts_characters_not_utf8_bytes(client, length):
    head = "\u00e9" * length
    client.responses["ai"]["data"]["text"] = f" \n{head}\nsecond line"
    client.settings.write_text(json.dumps(client.responses))
    result = client.call({"text": "synthetic text"})
    assert not result.get("isError"), result
    expected = head if length <= 200 else head[:197] + "..."
    assert _records(client)[-1]["entry"]["text"] == f"Summarised <input>: {expected}"
    assert result["structuredContent"]["summary"] == f" \n{head}\nsecond line"




