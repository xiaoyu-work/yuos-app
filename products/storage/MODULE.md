# Storage Product

Own `storage-manager`'s six MCP tools for inventory, health, read-only
filesystem checks, mounting, unmounting and ejecting devices.

| Path | Responsibility |
| --- | --- |
| `apps/storage-manager/app.json` | Separate observation, diagnosis and exact device mount scopes |
| `apps/storage-manager/main.py` | `lsblk` inventory and UDisks2 (`udisksctl`, `Filesystem.Check` over D-Bus) calls as the user |
| `apps/storage-manager/server.py` | Direct SDK MCP handlers |
| `package.json` | Product-owned staging and test inputs |

The App runs as the logged-in user and calls UDisks2 directly; polkit
(`org.freedesktop.udisks2.*`) authorizes mount, unmount, power-off and checks.
Observation uses `sys.observe` scope `storage`, health/check use `sys.storage`
scope `diagnose`, and mount/unmount/eject use the device path under
`sys.mount`. UDisks2 errors are returned unchanged.

```bash
python3 tools/stage.py storage --root build/storage-stage
```

## Desktop widgets

The `storage-manager` `volumes` desktop widget uses read-only
`storage-manager.widget_volumes`: free and total space of mounted volumes. It
returns a bounded declarative snapshot that the OS validates and renders.
Selecting its title opens Settings → System → Storage.
