# Backup and Recovery Product

Own the `backup-center` App's seven MCP tools for local Restic repositories
and `system-snapshot`'s five tools for whole-system recovery. These remain
distinct contracts and must not inherit one another's permissions.

| Path | Responsibility |
| --- | --- |
| `apps/backup-center/app.json` | Repository/source/destination scopes, credential reference and explicit confirmation |
| `apps/backup-center/main.py`, `server.py` | `restic` run as the user; password from the Yu OS credential store |
| `apps/system-snapshot/app.json` | Named observation, machine-wide snapshot authority and rollback confirmation |
| `apps/system-snapshot/main.py`, `server.py` | `snapper -c root` through snapperd D-Bus; rollback through `pkexec snapper` |
| `package.json` | Product-owned staging and test inputs |

`backup-center` resolves the credential reference with
`yuos_sdk.credentials` and passes it to `restic` as `RESTIC_PASSWORD`.
Restore, forget and retention require explicit confirmation.

`system-snapshot` uses Snapper's `root` configuration; snapperd authorizes
list/create/delete by the config's `ALLOW_USERS`/`ALLOW_GROUPS`. Rollback
switches the default subvolume and runs `pkexec snapper --no-dbus rollback`
(polkit `org.freedesktop.policykit.exec`). Snapshot IDs are Snapper numbers.

```bash
python3 tools/stage.py backup-recovery --root build/backup-recovery-stage
```