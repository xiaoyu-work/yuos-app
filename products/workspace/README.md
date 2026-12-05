# Workspace

Workspace gathers references to files, Yu Mail messages and local Calendar
events into user-named collections. Each collection has custom tags, notes and
AI conversations scoped to its saved content.

The interface is a Yu OS-managed Web App, not a standalone website. Source items
remain in their owning Apps; Workspace reads and saves files through the
authenticated App Gateway. AI requests use the configured Yu OS AI service.

From the repository root, validate and stage with:

```bash
python3 tools/test.py workspace
python3 tools/stage.py workspace --root build/workspace-stage
```
