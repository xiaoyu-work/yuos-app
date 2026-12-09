# Workspace

Workspace is the project studio for your OS Workspaces. It brings shared files
and folders together with Yu Mail messages, local Calendar events, and native
project deliverables—documents, slide decks, spreadsheets and checklists—on an
infinite canvas with in-place split-pane editing, colored tags, filtering,
sorting and confirmed AI follow-up actions (saving mail drafts, scheduling
events and adding tasks).

Workspace ships as a native Yu OS desktop window (`native/yuos-workspace`,
rendering the local `web/` Studio interface over `QWebChannel` without opening
an external browser or network port) and also embeds directly in the Agent Web
`Workspaces -> Studio` tab. Source items remain in their owning Apps; Workspace
reads and saves files through the authenticated App Gateway, and AI requests use
the configured Yu OS AI service.

From the repository root, validate and build with:

```bash
python3 tools/test.py workspace
python3 tools/native_build.py workspace build --release --install-root build/workspace-install
```
