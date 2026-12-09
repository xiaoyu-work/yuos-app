# Workspace Product

A workbench over the OS Workspaces: shared files, custom tags, notes, scoped AI
conversations, MCP tools, Web UI and desktop launcher.

| Path | Responsibility |
| --- | --- |
| `apps/workspace/app.json` | App identity, AI policy, App Gateway calls and MCP effects |
| `apps/workspace/main.py` | OS Workspaces and shared files via `yuos_sdk.workspaces`; SQLite for deliverables (`doc`, `deck`, `sheet`, `widget`), canvas layout, section frames, colored tags, mail/event references, notes and AI conversations |
| `apps/workspace/server.py` | Authenticated MCP bindings |
| `web/` | Infinite project canvas, detail list view, multi-tab split workbench (documents, slides, spreadsheets, file/mail/event readers) and scoped AI action drawer |
| `desktop/` | Launcher, desktop entry and icon |
| `package.json` | Product staging and installed assets |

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
python3 tools/stage.py workspace --root build/workspace-stage
```
