# Mail Source Provenance

`products/mail/` is a first-party standalone Yu OS application covered by the
repository root [LICENSE](../../LICENSE).

The historical vendored Mozilla/Thunderbird source tree and XPI extension were
retired and removed in favor of a lightweight, headless-capable Python/SQLite
mailbox engine (`apps/email/`), brokered-first IMAP/SMTP and optional
[pimalaya/himalaya](https://github.com/pimalaya/himalaya) CLI compatibility,
plus a first-party three-pane Web UI (`web/`) and desktop launcher (`desktop/`).
