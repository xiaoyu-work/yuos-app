# Maintenance Product

Own `config-editor`'s four MCP tools and `systemd`'s seven service-management
tools, without merging their authority.

| Path | Responsibility |
| --- | --- |
| `apps/config-editor/app.json` | Exact target/source grants and apply/restore confirmation |
| `apps/config-editor/main.py`, `server.py` | Standard validators (`visudo`, `sshd -t`, `findmnt --verify`, `sh -n`, JSON) and one `pkexec` copy per apply/restore |
| `apps/systemd/` | `systemctl` (systemd D-Bus, polkit `org.freedesktop.systemd1.manage-units`/`manage-unit-files`) |
| `package.json` | Product-owned staging and test inputs |

Every config-editor tool requires `sys.config` for its `/etc` target;
validate/apply also require `fs.read` for the staged source. Writing `/etc`
needs root and there is no standard D-Bus service for arbitrary config files,
so apply/restore run a single `pkexec /bin/sh` copy step (polkit
`org.freedesktop.policykit.exec`). Apply keeps the previous file in the App
data directory and returns its backup token for restore.

Systemd status uses `sys.observe` for the unit; start/stop/restart/reload/
enable/disable use `sys.service` for the unit. systemd and polkit own the
actual authorization and execution.

```bash
python3 tools/stage.py maintenance --root build/maintenance-stage
```