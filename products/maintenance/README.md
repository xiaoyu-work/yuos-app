# Maintenance

`config-editor` exposes inspect, validate, apply and restore MCP tools for
system configuration files. It validates with the file's standard checker and
writes through `pkexec` after polkit authentication, keeping a backup token for
restore.

`systemd` exposes status/start/stop/restart/reload/enable/disable MCP tools
through `systemctl`; polkit authorizes unit changes.

See [MODULE.md](MODULE.md) for source responsibilities and commands.