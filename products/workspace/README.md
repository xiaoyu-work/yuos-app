# Workspace

Workspace is the project studio for your OS Workspaces. It brings shared files
and folders together with Yu Mail messages, local Calendar events, and native
project deliverables—documents, slide decks, spreadsheets and checklists—on an
infinite canvas with in-place split-pane editing, colored tags, filtering,
sorting and confirmed AI follow-up actions (saving mail drafts, scheduling
events and adding tasks).

The interface is a Yu OS-managed Web App, not a standalone website. Source items
remain in their owning Apps; Workspace reads and saves files through the
authenticated App Gateway. AI requests use the configured Yu OS AI service.

From the repository root, validate and stage with:

```bash
python3 tools/test.py workspace
python3 tools/stage.py workspace --root build/workspace-stage
```
