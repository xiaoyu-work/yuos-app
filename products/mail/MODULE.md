# Mail Product

## Responsibility

Own the standalone headless-capable Yu Mail product (`email`), its six AI
business operations, three-pane Web UI, and desktop launcher assets. Yu OS owns
privileged App hosting, sandboxed egress, AI policy/budgets, and signed package
installation.

| Path | Responsibility |
| --- | --- |
| `apps/email/main.py` | Headless SQLite mailbox engine (`accounts`, `folders`, `list`, `search`, `read`, `native_message`, `native_draft`, `send`, `draft_save`, `draft_send`, `move`, `invite_respond`, `attachment_download`, `attachment_file`, `sync`, `draft`) |
| `apps/email/transport.py` | Brokered-first IMAP/SMTP (`yuos_sdk.egress` + `yuos_sdk.smtp`), MIME parser, and optional `himalaya` CLI adapter |
| `apps/email/ai_helpers.py` | Six AI operations (`summarize`, `smart_reply`, `smart_compose`, `translate`, `triage`, `chat`) |
| `apps/email/server.py`, `apps/email/app.json` | Single authenticated MCP service and manifest |
| `web/` | Bilingual (`zh-CN` / `en`) three-pane Yu Mail Web UI |
| `desktop/`, `package.json` | Desktop launcher (`yuos-mail`, `com.yuos.Mail.desktop`, icon) staged into `yuos-app-mail-desktop` |
| `PROVENANCE.md` | First-party provenance and architectural lineage |

Yu Mail runs completely standalone without Thunderbird, X11/Wayland, or an
active Agent loop. Its private SQLite store lives under `$YUOS_DATA_DIR/mail`
(`data.db.read` / `data.db.write` on `"mail"`), with arrival cursors in
`mail-sync` and idempotent submission receipts in `mail-requests`. Calling
`email.accounts` auto-initializes a ready local mailbox when empty and also
supports configuring IMAP/SMTP or `himalaya` accounts.

## Activity message objects

`email` declares `mail-message`, `mail-draft`, and `attachment-file` object
types. Message and draft IDs encode `[account_id, folder_id, rfc_message_id]`
in URL-safe base64 and resolve through `native_message` and `native_draft`.

```bash
yu app email accounts
yu app email read --account ACCOUNT_ID --id MESSAGE_REFERENCE_ID
yu activity attach-object ACTIVITY_ID --label "Source email" \
  --app email --type mail-message --object-id MESSAGE_REFERENCE_ID
```

## Packaging and validation

`yuos-app-mail` (`Architecture: all`) ships the headless `email` App and its
signed `web/` interface with zero GUI dependencies. `yuos-app-mail-desktop`
(`Architecture: all`) depends on `yuos-app-mail (= <version>)` and installs
`/usr/bin/yuos-mail`, `/usr/share/applications/com.yuos.Mail.desktop`, and the
product SVG icon without requiring Thunderbird.

From the repository root, run `python3 tools/test.py mail`.

## Desktop widgets

The `unread` desktop widget uses read-only `email.widget_unread`: the inbox
unread count and the eight newest unread subjects. It returns a bounded
declarative snapshot that the OS validates and renders. Each row links to that
message in the native Mail app, and the Compose action opens a new draft.

## Calendar invitations

`email.invite_respond` declares the `calendar-invitations` permission and calls
`yuos_sdk.calendar.apply_invitation` with the message's calendar attachment,
the selected mailbox address, and the message sender as organizer. `response`
is `accept`, `tentative`, or `decline` for requests and omitted for cancels.
The first call returns `{"status":"approval_required","approval_id":...}`;
after the owner chooses Allow Once, repeat the same call with `approval-id`.
Success returns `{"status":"applied","event_id":...,"response":...}`. Email
never sends RSVP, reads Calendar, or retries an indeterminate outcome.
