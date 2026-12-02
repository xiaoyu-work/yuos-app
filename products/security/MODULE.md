# Security Product

Own `security-center`'s seven read-only MCP tools, `firewall-manager`'s five
rule-management tools and `usb-guard`'s six device-management tools. This is
not a unified UI or permission domain.

| Path | Responsibility |
| --- | --- |
| `apps/security-center/app.json` | Sensitive `sys.security:audit` grant for all seven tools |
| `apps/security-center/main.py`, `server.py` | Journal, `ss`, `/etc/ssh`, group and LSM reads as the user |
| `apps/firewall-manager/` | firewalld rich rules through `firewall-cmd` (firewalld D-Bus, polkit `org.fedoraproject.FirewallD1.*`) |
| `apps/usb-guard/` | USBGuard D-Bus (`org.usbguard1`, polkit `org.usbguard.*`) and UDisks2 power-off for eject |
| `package.json` | Product-owned staging and test inputs |

Firewall status retains `sys.observe:firewall`; add/delete/clear/restore retain
`net.firewall:manage`. Input rules go to the zone of the interface (or the
default zone); output rules go to the `yuos-output` firewalld policy
(HOST -> ANY). Rule IDs are `<zone|policy>:<name>|<rich rule>`. Clear saves the
removed rules to the App data directory and returns a backup token for restore.

USB status retains `sys.observe:usb`; control actions retain
`device.usb:control`. Devices are addressed by USBGuard `via-port` (for example
`1-2`). Block/unblock save the USBGuard rule set to the App data directory and
return a backup token for restore. Disabling, block, unblock, eject and restore
require explicit confirmation.

```bash
python3 tools/stage.py security --root build/security-stage
```