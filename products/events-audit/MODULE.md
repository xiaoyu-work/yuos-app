# Events and Audit Product

Own `event-center`'s three MCP tools and `log`'s four legacy activity-log tools.
Both assigned App sources have moved; system audit-service integration is
still pending and grouping does not merge event and audit authority.

| Path | Responsibility |
| --- | --- |
| `apps/event-center/app.json` | Sensitive `sys.events:observe` grant and bounded-query argument contract |
| `apps/event-center/main.py` | `journalctl --output=json` queries per source and `/proc` PID checks |
| `apps/event-center/server.py` | Direct SDK MCP handlers |
| `apps/log/` | Legacy JSONL read/tail/search/manual-write implementation and isolated direct/SDK tests |
| `package.json` | Product-owned staging and test inputs |

Preserve the installed `event-center` identity and existing event observation
authority. The App runs as the logged-in user and reads the systemd journal
directly: `udev`/`storage` use kernel messages (`--dmesg`, storage errors via
`--grep`), `systemd` uses PID 1, `security` uses the auth/authpriv facilities
and `process` uses systemd-coredump records. `watch-pid` reports whether the
process is running and its recent journal entries. System-wide entries follow
the user's `systemd-journal`/`adm` membership; journalctl errors are returned
unchanged.

`log` retains separate `data.log.read` and `data.log.write` Wild grants. Read is
newest-first, tail is chronological and search preserves stored order; manual
entries keep `source=user`. Unlike `event-center`, this does not read the journal:
it directly uses `YUOS_DATA_DIR/logs/audit.jsonl` (fallback `/var/lib/yuos`).
The App Host supplies an isolated data directory, so the filename and legacy
manifest description do not prove access to the OS's authoritative audit trail.
Do not mount the system audit file writable or append these unchained manual
entries to it. A typed, owner-scoped audit service and explicit manual-entry
semantics are pending; the OS retains audit integrity and persistence authority.
This source move preserves the existing file layout and copies no runtime logs.

```bash
python3 tools/test.py events-audit
python3 tools/stage.py events-audit --root build/events-audit-stage
```

`log` tests use temporary JSONL files; they do not read real audit records.