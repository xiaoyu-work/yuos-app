# Yu Mail

Standalone headless-capable Mail product (`email`) unifying CLI, Agent MCP,
three-pane Web UI, and desktop entry without external GUI dependencies.

## Features

- **Headless SQLite mailbox engine** under `$YUOS_DATA_DIR/mail`: accounts,
  standard folders (`INBOX`, `Drafts`, `Sent`, `Archive`, `Trash`), full-text
  search, SHA-256 reviewed drafts, exclusive MIME attachment downloads, arrival
  sync cursors, and idempotent `request-id` submission receipts.
- **Standard mail protocols**: brokered-first IMAP/SMTP (`yuos_sdk.egress` +
  `yuos_sdk.smtp`), optional `himalaya` CLI integration, and zero-config local
  mailbox bootstrap for immediate cloud/offline operation.
- **Integrated Mail AI**: `summarize`, `smart_reply`, `smart_compose`,
  `translate`, `triage`, `chat`, and `draft` gated through `yuos_sdk.ai`.
- **Unified three-pane Web & desktop UI**: bilingual (`zh-CN` / `en`) interface
  in `web/` plus `com.yuos.Mail.desktop` and `/usr/bin/yuos-mail` in
  `yuos-app-mail-desktop`.

```bash
yu app email accounts
yu app email folders --account ACCOUNT_ID
yu app email list --account ACCOUNT_ID --unread --max-results 10
yu app email send --account ACCOUNT_ID --to user@example.com --subject "Hello" --body "Ready."
```

## Validation

```bash
python3 tools/test.py mail
python3 tools/stage.py mail --root build/stage
```
