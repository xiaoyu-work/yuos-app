# Clipboard

`clipboard-manager` exposes status, MIME types, read, file-backed write and
confirmed clear through five MCP tools and its Web selection UI. Selection
read/write permissions and exact source-file authority remain separate.

The App runs wl-clipboard (`wl-paste`/`wl-copy`) in the desktop user's
Wayland session. No clipboard data or history is copied by this source migration.
See [MODULE.md](MODULE.md) for responsibilities and commands.
