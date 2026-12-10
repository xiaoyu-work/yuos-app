"""MCP tools for the Workspace Project Studio."""

from yuos_sdk import ai
from yuos_sdk.mcp import App, ToolResult

import main as workspace


app = App.from_manifest()


def _run(handler, *args, **kwargs):
    try:
        return ToolResult.structured(handler(*args, **kwargs))
    except (ValueError, ai.AiError) as error:
        return ToolResult.error(str(error))


@app.tool("workspace.widget_recent")
def widget_recent() -> dict:
    entries = []
    with workspace._db() as connection:
        for space in workspace._active():
            view = workspace._space(space["id"])
            entries += [
                (item["added"], item["title"], f"{space['name']} · {item['kind']}")
                for item in workspace._items(space["id"], view, connection)
            ]
    entries.sort(reverse=True)
    return {
        "title": "Recent workspace items",
        "detail": "Nothing added yet" if not entries else f"{len(entries)} items",
        "items": [
            {"title": (title or "Untitled")[:120], "detail": detail[:240]}
            for _, title, detail in entries[:8]
        ],
        "refresh_seconds": 300,
    }


@app.tool("workspace.spaces")
def spaces() -> ToolResult:
    return _run(workspace.spaces)


@app.tool("workspace.space_save")
def space_save(name: str, id: str | None = None) -> ToolResult:
    return _run(workspace.space_save, name, id)


@app.tool("workspace.space_archive")
def space_archive(id: str) -> ToolResult:
    return _run(workspace.space_archive, id)


@app.tool("workspace.overview")
def overview(space: str) -> ToolResult:
    return _run(workspace.overview, space)


@app.tool("workspace.add")
def add(
    space: str, kind: str, ref: str, tags: str = "",
    x: int | None = None, y: int | None = None,
) -> ToolResult:
    return _run(workspace.add, space, kind, ref, tags, x, y)


@app.tool("workspace.artifact_save")
def artifact_save(
    space: str, kind: str, title: str, content: str = "", tags: str = "",
    id: str | None = None, x: int | None = None, y: int | None = None,
) -> ToolResult:
    return _run(workspace.artifact_save, space, kind, title, content, tags, id, x, y)


@app.tool("workspace.open_item")
def open_item(space: str, id: str) -> ToolResult:
    return _run(workspace.open_item, space, id)


@app.tool("workspace.save_file")
def save_file(space: str, path: str, content: str) -> ToolResult:
    return _run(workspace.save_file, space, path, content)


@app.tool("workspace.launch_external")
def launch_external(target: str, path: str = "") -> ToolResult:
    return _run(workspace.launch_external, target, path)


@app.tool("workspace.remove")
def remove(space: str, id: str) -> ToolResult:
    return _run(workspace.remove, space, id)


@app.tool("workspace.tag")
def tag(space: str, id: str, tags: str, color: str | None = None) -> ToolResult:
    return _run(workspace.tag, space, id, tags, color or "")


@app.tool("workspace.tag_color")
def tag_color(space: str, tag: str, color: str) -> ToolResult:
    return _run(workspace.tag_color, space, tag, color)


@app.tool("workspace.layout_save")
def layout_save(space: str, updates: str) -> ToolResult:
    return _run(workspace.layout_save, space, updates)


@app.tool("workspace.section_save")
def section_save(
    space: str, title: str, color: str = "blue",
    x: int = 80, y: int = 80, w: int = 540, h: int = 380, id: str | None = None,
) -> ToolResult:
    return _run(workspace.section_save, space, title, color, x, y, w, h, id)


@app.tool("workspace.section_delete")
def section_delete(space: str, id: str) -> ToolResult:
    return _run(workspace.section_delete, space, id)


@app.tool("workspace.candidates")
def candidates(kind: str, query: str = "", location: str = ".") -> ToolResult:
    return _run(workspace.candidates, kind, query, location)


@app.tool("workspace.note_save")
def note_save(
    space: str, title: str, body: str, id: str | None = None, tags: str = "",
) -> ToolResult:
    return _run(workspace.note_save, space, title, body, id, tags)


@app.tool("workspace.note_delete")
def note_delete(id: str) -> ToolResult:
    return _run(workspace.note_delete, id)


@app.tool("workspace.messages")
def messages(chat: str) -> ToolResult:
    return _run(workspace.messages, chat)


@app.tool("workspace.chat_delete")
def chat_delete(id: str) -> ToolResult:
    return _run(workspace.chat_delete, id)


@app.tool("workspace.ask")
def ask(
    space: str, prompt: str, chat: str | None = None, items: str = "", mode: str = "auto",
) -> ToolResult:
    return _run(workspace.ask, space, prompt, chat, items, mode)


@app.tool("workspace.execute_action")
def execute_action(space: str, action: str, payload: str) -> ToolResult:
    return _run(workspace.execute_action, space, action, payload)


@app.tool("workspace.save_document")
def save_document(space: str, title: str, body: str, path: str) -> ToolResult:
    return _run(workspace.save_document, space, title, body, path)


if __name__ == "__main__":
    app.serve()
