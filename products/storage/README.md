# Storage

`storage-manager` exposes six MCP tools for device inventory, health,
read-only filesystem checks, mounting, unmounting and safe ejection.
It preserves separate observation/diagnostic permissions and exact-device
mount authority.

It talks to UDisks2 directly as the logged-in user (`udisksctl` and the
`org.freedesktop.UDisks2` D-Bus API); polkit authorizes privileged requests.

See [MODULE.md](MODULE.md) for source navigation and commands.