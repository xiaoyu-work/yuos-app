"""MCP tools for the Workspace App."""

from yuos_sdk import ai
from yuos_sdk.mcp import App, ToolResult

import main as workspace


app = App.from_manifest()


def _run(handler, *args, **kwargs):
    try:
        return ToolResult.structured(handler(*args, **kwargs))
    except (ValueError, ai.AiError) as error:
        return ToolResult.error(str(error))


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
def add(space: str, kind: str, ref: str, tags: str = "") -> ToolResult:
    return _run(workspace.add, space, kind, ref, tags)


@app.tool("workspace.remove")
def remove(space: str, id: str) -> ToolResult:
    return _run(workspace.remove, space, id)


@app.tool("workspace.tag")
def tag(space: str, id: str, tags: str) -> ToolResult:
    return _run(workspace.tag, space, id, tags)


@app.tool("workspace.candidates")
def candidates(kind: str, query: str = "", location: str = ".") -> ToolResult:
    return _run(workspace.candidates, kind, query, location)


@app.tool("workspace.note_save")
def note_save(
    space: str, title: str, body: str, id: str | None = None, tags: str = ""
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
def ask(space: str, prompt: str, chat: str | None = None, items: str = "") -> ToolResult:
    return _run(workspace.ask, space, prompt, chat, items)


@app.tool("workspace.save_document")
def save_document(space: str, title: str, body: str, path: str) -> ToolResult:
    return _run(workspace.save_document, space, title, body, path)


if __name__ == "__main__":
    app.serve()
