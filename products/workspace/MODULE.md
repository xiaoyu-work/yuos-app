# Workspace Product

A workbench over the OS Workspaces: shared files, custom tags, notes, scoped AI
conversations, MCP tools, Web UI and desktop launcher.

| Path | Responsibility |
| --- | --- |
| `apps/workspace/app.json` | App identity, native binary entrypoint, AI policy, App Gateway calls and MCP effects |
| `apps/workspace/main.py` | OS Workspaces and shared files/objects via `yuos_sdk.workspaces`; SQLite for deliverables (`doc`, `deck`, `sheet`, `widget`), canvas layout, section frames, colored tags, notes and AI conversations; stdio bridge for the native window |
| `apps/workspace/server.py` | Authenticated MCP bindings |
| `native/yuos-workspace/` | C++/Qt6WebEngine native Wayland desktop window (`yuos-workspace://` local scheme + `QWebChannel` pipe bridge, zero network sockets) and MCP entrypoint forwarder |
| `web/` | Shared infinite project canvas, detail list view, multi-tab split workbench and scoped AI action drawer (used by both the native window and the Agent Web Studio tab) |
| `package.json` | Native CMake build, payload declaration and Web UI staging |

A Workspace and the files shared with it are OS data (`system.workspace.control`),
so the Agent and Files see the same Workspace. Archiving here archives it in the
OS; the Agent's and OS notes appear read-only. Deleting, owner notes and
Activity membership stay with the owner surfaces.

Files, Email and Calendar remain authoritative for their content. Workspace
uses only declared `app_calls` and the owning App's `app_access` allowlist; it
does not copy their stores or bypass the OS Gateway. AI receives only the
selected Workspace's saved item context and conversation history. External
content is treated as untrusted input.

```bash
python3 tools/test.py workspace
python3 tools/native_build.py workspace build --release --install-root build/workspace-install
```

## Desktop widgets

The `recent` desktop widget uses read-only `workspace.widget_recent`: the eight
most recently added items across active Workspaces. It returns a bounded
declarative snapshot that the OS validates and renders. Selecting the widget
title opens the native Workspace app.
