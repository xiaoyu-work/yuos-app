from types import SimpleNamespace

import pathlib

import pytest

from test_support import load_local_module

workspace = load_local_module(pathlib.Path(__file__).resolve().parent / "main.py", "workspace_main")


@pytest.fixture
def store(tmp_path, monkeypatch):
    monkeypatch.setattr(workspace, "_DB_PATH", tmp_path / "workspace.db")
    return workspace


def test_custom_tags_and_notes_are_scoped_to_workspace(store):
    first = store.spaces()["spaces"][0]["id"]
    second = store.space_save("另一工作区")["id"]
    note = store.note_save(first, "计划", "下周完成", tags="项目, 自定义")

    store.tag(note["id"], "已确认, 项目")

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


def test_cannot_delete_the_last_workspace(store):
    only_space = store.spaces()["spaces"][0]["id"]
    with pytest.raises(ValueError, match="At least one workspace is required"):
        store.space_delete(only_space)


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
