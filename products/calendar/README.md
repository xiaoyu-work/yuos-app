# Calendar

Calendar and Tasks in one native Yu OS App: local events, tasks, ICS
import/export, and Google, Outlook and CalDAV sync. One Rust binary serves the
desktop GUI, the CLI operations and the MCP tools.

The `calendar` identity and its CLI/MCP contracts are unchanged. The OS owns
capability enforcement, OAuth sign-in and credential storage.

See [MODULE.md](MODULE.md) for layout and contracts.
