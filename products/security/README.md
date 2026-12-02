# Security

`security-center` exposes seven MCP tools for security summary, authentication,
SSH, sudo, mandatory access control, listening ports and security events,
read directly from the journal, `ss` and system configuration.

`firewall-manager` provides status/add/delete/clear/restore on firewalld
through `firewall-cmd`; polkit authorizes changes. Clear and restore require
explicit confirmation.

`usb-guard` provides status/authorize/block/unblock/eject/restore through the
USBGuard D-Bus API, with UDisks2 power-off for eject.

The three Apps keep separate permissions.

See [MODULE.md](MODULE.md) for source navigation and commands.