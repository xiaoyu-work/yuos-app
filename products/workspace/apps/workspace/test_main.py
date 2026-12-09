from types import SimpleNamespace

import pathlib
import uuid

import pytest

from test_support import load_local_module

workspace = load_local_module(pathlib.Path(__file__).resolve().parent / "main.py", "workspace_main")


class FakeOs:
    """In-memory stand-in for the OS Workspaces behind `yuos_sdk.workspaces`."""

    def __init__(self):
        self.items = {}

    def _view(self, id):
        if id not in self.items:
            raise ValueError("Workspace not found")
        return self.items[id]

    def list_workspaces(self):
        return [view["workspace"] for view in self.items.values()]

    def get(self, id):
        return self._view(id)

    def create(self, name, description="", context=""):
        id = str(uuid.uuid4())
        view = {
            "workspace": {
                "id": id, "name": name, "state": "active", "revision": 1,
                "created_at": f"2026-01-01T00:00:{len(self.items):02d}Z",
            },
            "tags": [], "objects": [], "notes": [],
        }
        self.items[id] = view
        return view

    def update(self, id, *, name=None, **_):
        self._view(id)["workspace"]["name"] = name
        return self._view(id)

    def archive(self, id, archived=True):
        self._view(id)["workspace"]["state"] = "archived" if archived else "active"
        return self._view(id)

    def share(self, id, path):
        view = self._view(id)
        view["tags"].append({
            "id": str(uuid.uuid4()), "path": path, "kind": "file",
            "created_at": "2026-01-01T00:00:00Z",
        })
        return view

    def unshare(self, id, share_id):
        view = self._view(id)
        view["tags"] = [tag for tag in view["tags"] if tag["id"] != share_id]
        return view

    def share_object(self, id, obj):
        view = self._view(id)
        view["objects"].append({
            "id": str(uuid.uuid4()),
            "workspace_id": id,
            "object": dict(obj),
            "created_at": "2026-01-01T00:00:00Z",
        })
        return view

    def unshare_object(self, id, member_id):
        view = self._view(id)
        view["objects"] = [m for m in view["objects"] if m["id"] != member_id]
        return view


@pytest.fixture
def store(tmp_path, monkeypatch):
    monkeypatch.setattr(workspace, "_DB_PATH", tmp_path / "workspace.db")
    fake = FakeOs()
    for name in (
        "list_workspaces", "get", "create", "update", "archive",
        "share", "unshare", "share_object", "unshare_object",
    ):
        monkeypatch.setattr(workspace.os_workspaces, name, getattr(fake, name))
    workspace.os = fake
    return workspace


def test_custom_tags_and_notes_are_scoped_to_workspace(store):
    first = store.spaces()["spaces"][0]["id"]
    second = store.space_save("另一工作区")["id"]
    note = store.note_save(first, "计划", "下周完成", tags="项目, 自定义")

    store.tag(first, note["id"], "已确认, 项目")

    first_overview = store.overview(first)
    second_overview = store.overview(second)
    assert first_overview["notes"][0]["tags"] == ["已确认", "项目"]
    assert first_overview["tags"] == ["已确认", "项目"]
    assert second_overview["notes"] == []


def test_add_updates_existing_reference_without_duplicate(store, monkeypatch):
    space = store.spaces()["spaces"][0]["id"]
    monkeypatch.setattr(workspace, "_describe", lambda kind, ref: ("report.md", {"size": 20}))

    first = store.add(space, "file", "/home/user/report.md", "draft")
    second = store.add(space, "file", "/home/user/report.md", "reviewed")

    assert first["id"] == second["id"]
    assert second["tags"] == ["reviewed"]
    assert store.overview(space)["counts"]["items"] == 1


def test_ai_context_uses_only_the_selected_workspace(store, monkeypatch):
    first = store.spaces()["spaces"][0]["id"]
    second = store.space_save("Private")["id"]
    monkeypatch.setattr(workspace, "_describe", lambda kind, ref: (ref, {}))
    store.add(first, "file", "/docs/first.txt")
    store.add(second, "file", "/docs/second.txt")
    monkeypatch.setattr(
        workspace, "_call",
        lambda app, tool, args: {"content": f"content for {args['path']}"},
    )
    prompts = []
    monkeypatch.setattr(
        workspace.ai, "chat",
        lambda prompt, **kwargs: prompts.append(prompt) or SimpleNamespace(
            output=SimpleNamespace(text="answer")
        ),
    )

    result = store.ask(first, "Summarize this workspace")

    assert result["answer"] == "answer"
    assert "content for /docs/first.txt" in prompts[0]
    assert "/docs/second.txt" not in prompts[0]


def test_cannot_archive_the_last_workspace(store):
    only_space = store.spaces()["spaces"][0]["id"]
    with pytest.raises(ValueError, match="At least one workspace is required"):
        store.space_archive(only_space)


def test_files_shared_elsewhere_appear_and_unsharing_removes_them(store):
    space = store.spaces()["spaces"][0]["id"]
    store.os.share(space, "/home/user/from-files-app.txt")

    shared = store.overview(space)["items"]
    assert [item["title"] for item in shared] == ["from-files-app.txt"]

    store.tag(space, shared[0]["id"], "keep")
    assert store.overview(space)["items"][0]["tags"] == ["keep"]
    store.remove(space, shared[0]["id"])
    assert store.overview(space)["items"] == []


def test_mail_and_events_shared_via_os_objects_appear_and_sync(store, monkeypatch):
    space = store.spaces()["spaces"][0]["id"]
    monkeypatch.setattr(
        workspace, "_describe",
        lambda kind, ref: ("Partner update", {"id": ref, "subject": "Partner update", "from": "Maya"}),
    )
    store.os.share_object(space, {"app_id": "email", "object_type": "mail-message", "object_id": "msg-42"})

    items = store.overview(space)["items"]
    assert len(items) == 1 and items[0]["kind"] == "mail" and items[0]["title"] == "Partner update"
    store.tag(space, items[0]["id"], "Legal")
    assert store.overview(space)["items"][0]["tags"] == ["Legal"]
    store.remove(space, items[0]["id"])
    assert store.os.get(space)["objects"] == []


def test_os_notes_are_read_only_in_the_workbench(store):
    space = store.spaces()["spaces"][0]["id"]
    store.os.get(space)["notes"].append({
        "id": "n1", "title": "Findings", "content": "from the agent",
        "source": "agent_report", "updated_at": "2026-01-02T00:00:00Z",
    })

    note = store.overview(space)["notes"][0]
    assert note["readonly"] and note["source"] == "agent_report"
    with pytest.raises(ValueError, match="read-only"):
        store.tag(space, "n1", "x")


def test_saved_ai_document_is_added_to_its_workspace(store, monkeypatch):
    space = store.spaces()["spaces"][0]["id"]
    calls = []

    def app_call(app, tool, args):
        calls.append((tool, args))
        return {"path": args["path"]}

    monkeypatch.setattr(workspace, "_call", app_call)
    result = store.save_document(space, "会议纪要", "# 评审", "/home/user/Documents/meeting.md")

    assert [tool for tool, _ in calls] == ["fs.mkdir", "fs.write"]
    assert result["item"]["tags"] == ["AI Generated"]
    assert store.overview(space)["counts"]["files"] == 1


def test_deliverables_open_in_canvas_and_respect_ai_lock(store, monkeypatch):
    space = store.spaces()["spaces"][0]["id"]
    deck = store.artifact_save(space, "deck", "Launch Deck", tags="Q1")
    secret_doc = store.artifact_save(space, "doc", "Confidential Terms", "# Do not share")

    opened = store.open_item(space, deck["id"])
    assert opened["viewer"] == "deck" and len(opened["slides"]) == 3

    store.layout_save(space, f'[{{"id": "{secret_doc["id"]}", "ai_enabled": false}}]')
    prompts = []
    monkeypatch.setattr(
        workspace.ai, "chat",
        lambda prompt, **kwargs: prompts.append(prompt) or SimpleNamespace(
            output=SimpleNamespace(
                text='Summary ready.\n```yuos-proposal\n{"type":"calendar_task","title":"Send deck","due":"2026-12-12"}\n```'
            )
        ),
    )

    reply = store.ask(space, "Prepare tasks")
    assert "Launch Deck" in prompts[0]
    assert "Confidential Terms" not in prompts[0]
    assert reply["proposals"] == [{"type": "calendar_task", "title": "Send deck", "due": "2026-12-12"}]


def test_confirmed_derivative_actions_call_mail_and_calendar(store, monkeypatch):
    space = store.spaces()["spaces"][0]["id"]
    recorded = []

    def fake_gateway(app_id, tool, args):
        recorded.append((app_id, tool, args))
        if tool == "email.accounts":
            return {"accounts": [{"id": "work"}]}
        return {"id": "created-1", **args}

    monkeypatch.setattr(workspace, "_call", fake_gateway)
    store.execute_action(
        space, "email_draft",
        '{"to": "maya@northwind.co", "subject": "Re: Launch", "body": "Confirmed."}',
    )
    store.execute_action(
        space, "calendar_event",
        '{"title": "Dry run", "start": "2026-12-12T10:00:00"}',
    )

    assert [tool for _, tool, _ in recorded] == ["email.accounts", "email.draft_save", "calendar.create"]
    assert store.overview(space)["counts"]["events"] == 1


def test_desktop_window_server_enforces_session_token(store):
    import json
    import threading
    import urllib.error
    import urllib.request

    server = store._build_desktop_server("secret-tok")
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    port = server.server_address[1]
    try:
        html = urllib.request.urlopen(f"http://127.0.0.1:{port}/s/secret-tok/").read().decode("utf-8")
        assert "<title>Workspace</title>" in html

        req = urllib.request.Request(
            f"http://127.0.0.1:{port}/s/secret-tok/rpc",
            data=b'{"name":"workspace.spaces","args":{}}',
            headers={"X-Workspace-Token": "secret-tok", "Content-Type": "application/json"},
        )
        reply = json.loads(urllib.request.urlopen(req).read())
        assert reply["result"]["spaces"][0]["name"] == "My Workspace"

        bad_req = urllib.request.Request(
            f"http://127.0.0.1:{port}/s/secret-tok/rpc",
            data=b'{"name":"workspace.spaces","args":{}}',
        )
        with pytest.raises(urllib.error.HTTPError) as exc:
            urllib.request.urlopen(bad_req)
        assert exc.value.code == 403
    finally:
        server.shutdown()
        server.server_close()
