# Backup and Recovery

`backup-center` manages local Restic repositories through seven MCP tools:
initialize, list snapshots, check, back up, restore, forget and retain. It runs
`restic` as the user with the password loaded from the Yu OS credential store.
Restore, forgetting a snapshot and retention pruning require explicit
confirmation.

`system-snapshot` exposes five tools to inspect support, list, create and
delete Snapper recovery points, or roll back after confirmation.

The two Apps keep separate permissions and never call each other.

See [MODULE.md](MODULE.md) for source navigation and commands.