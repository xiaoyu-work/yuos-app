# Yu Mail (`email`)

`email` is the single authenticated App identity for Yu Mail, serving CLI
commands, system Agent MCP tools, and the three-pane Web UI (`../../web/`).

## Operations and MCP tools

- **Mailbox**: `accounts`, `folders`, `list`, `search`, `read`,
  `native_message`, `native_draft`, `send`, `draft_save`, `draft_send`, `move`,
  `attachment_download`, `attachment_file`, `sync`
- **AI assistance**: `draft`, `summarize`, `smart_reply`, `smart_compose`,
  `translate`, `triage`, `chat`

## Validation

```bash
python3 tools/test.py mail
```
