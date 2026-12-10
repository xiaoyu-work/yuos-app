# Diagnostics Product

Own `hardware-center`'s nine hardware inventory tools, `crash-doctor`'s
three crash inspection tools and `netdiag`'s five network diagnostic tools.
The product groups diagnostic interfaces, not their permissions.

| Path | Responsibility |
| --- | --- |
| `apps/hardware-center/app.json` | Nine tools with the exact named hardware observation scope |
| `apps/hardware-center/main.py`, `server.py` | `lscpu`/`lspci`/`lsusb`/`lsblk` and `/proc`/`/sys` reads; direct SDK MCP handlers |
| `apps/crash-doctor/app.json` | Sensitive crash scope, bounded queries and coredump selector |
| `apps/crash-doctor/main.py`, `server.py` | `journalctl` coredump/error queries and `coredumpctl info` backtraces |
| `apps/netdiag/app.json` | Network observation and exact target resolution/probe needs |
| `apps/netdiag/main.py`, `server.py` | `ip -json`, `resolvectl query` and a stdlib TCP connect probe |
| `package.json` | Product-owned staging and test inputs |

All three Apps run as the logged-in user and read standard system sources
directly; tool errors are returned unchanged. `hardware-center` keeps
`sys.observe` scope `hardware`, `crash-doctor` keeps `sys.crash` scope
`system` (journal access follows the user's `systemd-journal`/`adm`
membership), and `netdiag` keeps its separate observation, resolution and
probe scopes.

```bash
python3 tools/stage.py diagnostics --root build/diagnostics-stage
```

## Desktop widgets

The `hardware-center` `status` desktop widget uses read-only
`hardware-center.widget_status`: load average, memory, root disk usage and the
hottest thermal zone. It returns a bounded declarative snapshot that the OS
validates and renders. Selecting its title opens Settings → System.
