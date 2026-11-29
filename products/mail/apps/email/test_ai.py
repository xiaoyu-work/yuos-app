"""Shared Yu Mail AI business behavior, validation, authority and MCP contract."""

from __future__ import annotations

import inspect
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from unittest.mock import Mock

import pytest
from test_support import load_local_module, stage_source_platform_fixture


HERE = Path(__file__).parent
PROCESS_APP = HERE
main = load_local_module(HERE / "ai_helpers.py", "yuos_test_mail_ai_main")
MANIFEST = json.loads((HERE / "app.json").read_text(encoding="utf-8"))
CASES = [
    ("summarize", {"body": "Please review by Friday.", "subject": "Q3", "sender": "alex"},
     '{"summary":"Review Q3","key_points":["Plan"],"action_items":["Review"],"sentiment":"urgent"}', 3000),
    ("smart_reply", {"thread": "Can you review?", "sender": "alex", "intent": "accept"},
     '{"formal":"Certainly.","casual":"Sure!","short":"Yes."}', 4000),
    ("smart_compose", {"intent": "ask for more time", "recipient": "alex", "style": "short"},
     '{"body":"Could we extend?","subject":"Deadline"}', 4000),
    ("translate", {"text": "Bonjour", "target": "English"}, "Hello", 4000),
    ("triage", {"sender": "alex", "subject": "Deadline", "has_attachments": True},
     '{"category":"work","tags":["DEADLINE"],"priority":"high","reason":"Due today."}', 1000),
    ("chat", {"question": "When?", "context_json": '[{"sender":"alex","subject":"Review","date":"Friday","snippet":"Due"}]'},
     "Friday [1]. Not [99].", 3000),
]


@pytest.fixture(scope="module", autouse=True)
def native_source_fixture(tmp_path_factory):
    root = tmp_path_factory.mktemp("mail-source-platform")
    stage_source_platform_fixture(root)
    app = root / "products/mail/apps/email"
    app.mkdir(parents=True)
    for name in ("main.py", "ai_helpers.py", "transport.py", "server.py", "app.json"):
        shutil.copy2(HERE / name, app / name)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(sys.modules[__name__], "PROCESS_APP", app)
        yield


def response(text):
    return main.ai.AiResponse(
        text=text, model="fake-model", provider="fake",
        usage=main.ai.Usage(input_tokens=10, output_tokens=20, units=30),
        budget=main.ai.Budget(period="2024-01", units_used=100, units_cap=500_000),
        review=main.ai.Review(safety="strict", prompt_redacted=False),
    )


@pytest.fixture
def effects(monkeypatch):
    require, chat, remember = Mock(), Mock(), Mock()
    monkeypatch.setattr(main.policy, "require", require)
    monkeypatch.setattr(main.ai, "chat", chat)
    monkeypatch.setattr(main.memory, "remember", remember)
    return require, chat, remember


@pytest.mark.parametrize("verb,args,text,units", CASES)
def test_business_response_and_exact_authority(verb, args, text, units, effects):
    require, model, remember = effects
    model.return_value = response(text)
    result = main.HANDLERS[verb](**args)
    require.assert_called_once_with("ai.chat.untrusted", wild=True)
    assert model.call_args.kwargs["origin"] == "external-content"
    assert model.call_args.kwargs["max_units"] == units
    assert result["model"] == "fake-model"
    assert result["budget"]["units_cap"] == 500_000
    assert result["usage"]["units"] == 30
    assert result["review"] == {"safety": "strict", "prompt_redacted": False}
    if verb in ("summarize", "triage"):
        remember.assert_called_once()
        assert remember.call_args.kwargs["source"] == "email"
    else:
        remember.assert_not_called()
    expected = {
        "summarize": ("summary", "Review Q3"),
        "smart_reply": ("suggestions", {"formal": "Certainly.", "casual": "Sure!", "short": "Yes."}),
        "smart_compose": ("body", "Could we extend?"),
        "translate": ("translation", "Hello"),
        "triage": ("tags", ["deadline"]),
        "chat": ("citations", [1]),
    }
    key, value = expected[verb]
    assert result[key] == value


def invalid_cases():
    valid = {name: args for name, args, _, _ in CASES}
    for tool in [t for t in MANIFEST["mcp"]["tools"] if t["name"].split(".")[1] in main.HANDLERS]:
        verb = tool["name"].split(".")[1]
        yield verb, {**valid[verb], "unknown": "value"}
        for arg in tool["args"]:
            wrong = [None, 1, [], {}]
            wrong += [True, False] if arg["kind"] == "text" else ["true", "false", ""]
            for value in wrong:
                yield verb, {**valid[verb], arg["name"]: value}
            if arg["required"]:
                yield verb, {key: value for key, value in valid[verb].items() if key != arg["name"]}
                yield verb, {**valid[verb], arg["name"]: " \n "}
    for verb, args in [
        ("summarize", {"body": "Hi", "from": "alex"}),
        ("smart_reply", {"thread": "Hi", "my-intent": "decline"}),
        ("smart_compose", {"intent": "Hi", "to": "alex"}),
        ("triage", {"subject": "Hi", "has-attachments": True}),
        ("chat", {"question": "Hi", "context-json": "[]"}),
        ("smart_compose", {"intent": "Hi", "style": "unknown"}),
        ("triage", {}),
        ("triage", {"subject": " ", "sender": "\n", "snippet": "  "}),
        ("chat", {"question": "Hi", "lang": ""}),
    ]:
        yield verb, args
    for context in ("not-json", "{}", "null", "[1]", "[null]", '[{"snippet":false}]',
                    '[{"sender":1}]', '[{"from":"old spelling"}]', '[{"unknown":"x"}]',
                    '[{"snippet":NaN}]', '[{"snippet":Infinity}]',
                    json.dumps([{}] * 20 + [{"snippet": False}])):
        yield "chat", {"question": "Hi", "context_json": context}


@pytest.mark.parametrize("verb,args", list(invalid_cases()))
def test_invalid_input_has_no_effects(verb, args, effects):
    handler = main.HANDLERS[verb]
    try:
        inspect.signature(handler).bind(**args)
    except TypeError:
        with pytest.raises(TypeError):
            handler(**args)
    else:
        assert "error" in handler(**args)
    for effect in effects:
        effect.assert_not_called()


@pytest.mark.parametrize("error,expected", [
    (main.ai.AiBudgetExceeded({"error": "over"}), {"error": "Monthly AI budget exceeded", "detail": {"error": "over"}}),
    (main.ai.AiSafetyViolation({"error": "unsafe"}), {"error": "safety violation", "detail": {"error": "unsafe"}}),
    (main.ai.AiDenied({"error": "no consent"}), {"error": "AI call denied", "detail": {"error": "no consent"}}),
    (main.ai.AiUnavailable("offline"), {"error": "AI unavailable: offline"}),
    (main.ai.AiError("failed"), {"error": "failed"}),
])
def test_ai_errors_remain_structured(error, expected, effects):
    effects[1].side_effect = error
    assert main.summarize(body="Hi") == expected
    effects[2].assert_not_called()


@pytest.mark.parametrize("error,expected", [
    (main.policy.PermissionDenied({"summary": "not granted", "verb": "ai.chat.untrusted"}),
     {"error": "not granted", "denial": {"summary": "not granted", "verb": "ai.chat.untrusted"}}),
    (main.policy.PolicyUnavailable("offline"), {"error": "capability check failed: offline"}),
])
def test_policy_errors_remain_structured(error, expected, effects):
    effects[0].side_effect = error
    assert main.translate(text="Hi", target="French") == expected
    effects[1].assert_not_called()
    effects[2].assert_not_called()


def test_memory_failure_is_only_narrow_optional_error(effects):
    effects[1].return_value = response('{"summary":"A summary"}')
    effects[2].side_effect = main.memory.MemoryError("unavailable")
    assert main.summarize(body="Hi")["summary"] == "A summary"
    effects[2].side_effect = RuntimeError("unexpected")
    with pytest.raises(RuntimeError, match="unexpected"):
        main.summarize(body="Hi")


@pytest.mark.parametrize("category,priority,remembered", [
    ("other", "normal", False), ("newsletter", "low", False),
    ("work", "normal", True), ("receipt", "low", True), ("other", "high", True),
])
def test_preserves_notable_triage_memory(category, priority, remembered, effects):
    effects[1].return_value = response(json.dumps({"category": category, "priority": priority}))
    main.triage(subject="A message")
    assert effects[2].called is remembered


def test_existing_response_repair_and_clamping(effects):
    for text in ('{"a":1}', '```json\n{"a":1}\n```', 'Here: {"a":1}.'):
        assert main._safe_loads(text) == {"a": 1}
    assert main._safe_loads("not json") is None
    effects[1].return_value = response("plain model text")
    assert main.summarize(body="Hi")["raw"] == "plain model text"
    effects[2].assert_not_called()
    assert main.smart_compose(intent="Hi")["body"] == "plain model text"
    effects[1].return_value = response('{"category":"invalid","priority":"invalid","tags":["INVOICE"]}')
    result = main.triage(subject="Hi")
    assert (result["category"], result["priority"], result["tags"]) == ("other", "normal", ["invoice"])


def test_prompt_limits_and_quoted_text(effects):
    effects[1].return_value = response("{}")
    assert main._strip_quoted("Hello\n_____\nOld") == "Hello"
    assert main._strip_quoted("Hello\n-- \nSignature") == "Hello"
    assert main._strip_quoted("") == ""
    main.summarize(body="Hello\nOn Monday old")
    assert "--- email body ---\nHello\n--- end ---" in effects[1].call_args.kwargs["prompt"]
    for verb, args, limit in [
        ("summarize", {"body": "x" * 50_000}, main.MAX_BODY_CHARS),
        ("smart_reply", {"thread": "x" * 50_000}, main.MAX_THREAD_CHARS),
        ("smart_compose", {"intent": "reply", "draft": "x" * 50_000}, main.MAX_DRAFT_CHARS),
        ("translate", {"text": "x" * 50_000, "target": "fr"}, main.MAX_BODY_CHARS),
    ]:
        main.HANDLERS[verb](**args)
        prompt = effects[1].call_args.kwargs["prompt"]
        assert "truncated" in prompt
        assert len(prompt) < limit + 500
    main.triage(snippet="x" * 5000)
    assert effects[1].call_args.kwargs["prompt"].count("x") == 1000
    context = [{"snippet": "x" * 1000}] * 25
    main.chat(question="Q", context_json=json.dumps(context))
    prompt = effects[1].call_args.kwargs["prompt"]
    assert "(20 messages)" in prompt
    assert "[21]" not in prompt
    snippets = [line.strip() for line in prompt.splitlines() if line.startswith("     ")]
    assert snippets == ["x" * 400] * 20


def test_manifest_is_single_schema_and_headless():
    assert MANIFEST["id"] == "email"
    assert MANIFEST["mcp"]["entry"] == "server.py"
    assert "native-host" not in MANIFEST["operations"]
    assert "thunderbird" not in MANIFEST.get("dependencies", {}).get("binaries", [])
    assert MANIFEST["ai"] == {"safety": "strict", "origins": ["trusted", "external-content"]}
    assert len([t for t in MANIFEST["mcp"]["tools"] if t["name"].split(".")[1] in main.HANDLERS]) == len(main.HANDLERS) == 6
    for tool in [t for t in MANIFEST["mcp"]["tools"] if t["name"].split(".")[1] in main.HANDLERS]:
        name = tool["name"].split(".")[1]
        parameters = inspect.signature(main.HANDLERS[name]).parameters
        assert set(parameters) == {arg["name"] for arg in tool["args"]}
        for arg in tool["args"]:
            parameter = parameters[arg["name"]]
            assert parameter.kind is inspect.Parameter.KEYWORD_ONLY
            assert arg["binding"] == "flag"
            assert arg["required"] is (parameter.default is inspect.Parameter.empty)
            if not arg["required"]:
                assert arg["default"] == parameter.default
            assert parameter.annotation == ("bool" if arg["kind"] == "bool" else "str")
        needs = tool["needs"]
        assert needs[0]["verb"] == "ai.chat.untrusted"
        assert needs[0]["scope"] == {"kind": "wild"}
        if name in ("summarize", "triage"):
            assert needs[1]["verb"] == "memory.write"
            assert needs[1]["scope"] == {
                "kind": "fixed", "scope": {"kind": "self-ref", "value": "email"},
            }
        else:
            assert len(needs) == 1
    source = (HERE / "ai_helpers.py").read_text(encoding="utf-8")
    for obsolete in ("argparse", "def run(", "cmd_", "_args_to_argv", "serve_manifest_operations",
                     "_on_call_tool", "_resolve_manifest_arguments", "_call_context"):
        assert obsolete not in source


DRIVER = r"""
import json, os, pathlib, runpy, sys
root, text, failure = sys.argv[1:]
os.environ["YUOS_APP_MANIFEST"] = str(pathlib.Path(root) / "app.json")
server = runpy.run_path(str(pathlib.Path(root) / "server.py"))
mail = server["mail"]
effects = []
def require(verb, **kwargs):
    effects.append(["policy", verb, kwargs])
    if failure == "policy":
        raise mail.policy.PermissionDenied({"summary": "not granted", "verb": verb})
    if failure == "unavailable-policy":
        raise mail.policy.PolicyUnavailable("offline")
def chat(**kwargs):
    effects.append(["ai", kwargs])
    errors = {
        "budget": mail.ai.AiBudgetExceeded({"error": "over"}),
        "safety": mail.ai.AiSafetyViolation({"error": "unsafe"}),
        "consent": mail.ai.AiDenied({"error": "no consent"}),
        "unavailable": mail.ai.AiUnavailable("offline"),
        "ai-error": mail.ai.AiError("failed"),
    }
    if failure in errors:
        raise errors[failure]
    return mail.ai.AiResponse(
        text=text, model="fake-model", provider="fake",
        usage=mail.ai.Usage(input_tokens=10, output_tokens=20, units=30),
        budget=mail.ai.Budget(period="2024-01", units_used=100, units_cap=500000),
        review=mail.ai.Review(safety="strict", prompt_redacted=False),
    )
def remember(**kwargs):
    effects.append(["memory", kwargs])
mail.policy.require, mail.ai.chat, mail.memory.remember = require, chat, remember
server["create_app"]().serve()
print("TEST_EFFECTS=" + json.dumps(effects), file=sys.stderr)
sys.exit(0)
"""


def mcp_request(verb, args, rid="request"):
    return {
        "jsonrpc": "2.0", "id": rid, "method": "tools/call",
        "params": {
            "name": f"email.{verb}", "arguments": args,
            "_meta": {"yuos.dev/call-context": {
                "wire_version": 1, "call_id": str(rid), "trace_id": "test-trace",
                "session_id": "test-session", "task_id": "test-task",
                "caller": {"kind": "system-agent", "id": "test-agent", "owner_uid": 1000},
            }},
        },
    }


def drive(requests=(), *, text="Hello", failure=""):
    raw = b"".join((json.dumps(request) + "\n").encode("utf-8") for request in requests)
    process = subprocess.run(
        [sys.executable, "-I", "-c", DRIVER, str(PROCESS_APP.resolve()), text, failure],
        input=raw, capture_output=True, timeout=20, cwd=PROCESS_APP,
        env={key: value for key, value in os.environ.items() if key not in ("YUOS_APP_MANIFEST", "YUOS_SESSION")},
    )
    stderr = process.stderr.decode("utf-8")
    effect_line = next((line for line in stderr.splitlines() if line.startswith("TEST_EFFECTS=")), None)
    assert effect_line is not None, f"Mail process fixture failed before reporting effects: {stderr}"
    effects = json.loads(effect_line.removeprefix("TEST_EFFECTS="))
    diagnostics = "\n".join(line for line in stderr.splitlines() if not line.startswith("TEST_EFFECTS="))
    replies = [json.loads(line) for line in process.stdout.decode("utf-8").splitlines()]
    return process.returncode, replies, effects, diagnostics


@pytest.mark.parametrize("verb,args,text,units", CASES)
def test_sdk_mcp_roundtrip(verb, args, text, units):
    status, replies, effects, diagnostics = drive([mcp_request(verb, args)], text=text)
    assert status == 0
    assert diagnostics == ""
    assert "structuredContent" in replies[0]["result"]
    assert effects[0] == ["policy", "ai.chat.untrusted", {"wild": True}]
    assert effects[1][1]["max_units"] == units
    assert effects[1][1]["origin"] == "external-content"
    assert len(effects) == (3 if verb in ("summarize", "triage") else 2)


def test_all_invalid_requests_rejected_before_any_effect():
    cases = list(invalid_cases())
    for start in range(0, len(cases), 16):
        batch = cases[start:start + 16]
        status, replies, effects, diagnostics = drive(
            [mcp_request(verb, args, str(i)) for i, (verb, args) in enumerate(batch)],
        )
        assert status == 0
        assert diagnostics == ""
        assert effects == []
        assert len(replies) == len(batch)
        for reply in replies:
            assert reply["result"]["isError"] is True


@pytest.mark.parametrize("failure", [
    "policy", "unavailable-policy", "budget", "safety", "consent", "unavailable", "ai-error",
])
def test_mcp_error_shapes(failure):
    args = {"text": "Bonjour", "target": "English"}
    status, replies, effects, _ = drive([mcp_request("translate", args)], failure=failure)
    assert status == 0
    assert replies[0]["result"]["isError"] is True
    assert "error" in replies[0]["result"]["structuredContent"]
    assert len(effects) == (1 if failure in ("policy", "unavailable-policy") else 2)


def test_sdk_requires_authenticated_mcp_metadata():
    request = mcp_request("translate", {"text": "Hi", "target": "French"})
    del request["params"]["_meta"]
    status, replies, effects, _ = drive([request])
    assert status == 0
    assert effects == []
    assert "authenticated" in replies[0]["error"]["message"]


def test_sdk_tools_list_matches_business_arguments():
    status, replies, effects, diagnostics = drive(
        [{"jsonrpc": "2.0", "id": "list", "method": "tools/list", "params": {}}],
    )
    assert status == 0
    assert effects == [] and diagnostics == ""
    tools = [t for t in replies[0]["result"]["tools"] if t["name"].split(".")[1] in main.HANDLERS]
    assert len(tools) == 6
    for tool in tools:
        verb = tool["name"].split(".")[1]
        schema = tool["inputSchema"]
        assert schema["additionalProperties"] is False
        assert set(schema["properties"]) == set(inspect.signature(main.HANDLERS[verb]).parameters)
