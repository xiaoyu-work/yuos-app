# Notifications

This product owns the complete native `yuos-notifications` Layer Shell
daemon, MCP, configuration/util libraries and original build/provenance inputs,
plus the complete Python `notify` facade and its tests.
The installed binary remains `/usr/bin/yuos-notifications`, with identity
`com.yuos.Notifications`; the independent native package is
`yuos-app-notifications-desktop`.

The native GUI, like upstream COSMIC Notifications, owns
`org.freedesktop.Notifications` on the user's session bus. Native MCP calls that
same interface (Notify / CloseNotification) directly.

The Web UI shares a sidebar and compose/receipt layout across both authenticated
entries, in English or Chinese according to the browser locale. `notify` shows
its own source history and send form; `yuos-notifications` shows only post
receipts from the current page, native post options and exact-ID dismissal.
Each entry shows its own latest backend response. Window controls and the
popup-mute preference remain on their existing system surfaces.

## Native MCP

- `notify.post` keeps summary/body, sender label, theme icon, timeout and
  transient fields and calls `Notify`; it returns the numeric notification id
  as a string. `dedupe_key` is accepted and ignored.
- `notify.close` takes that id and calls `CloseNotification`.
- `expire_ms` is the freedesktop timeout (-1 default, 0 never, positive ms);
  `transient` sets the freedesktop `transient` hint.

The original native popup renders markup and non-default actions as upstream.
Native popup mute retains its original key and schema in App HOME.

The full original 40-file fork plus the new presentation/tests is retained:
standalone lock, nested crates, `.cargo`, Debian/Nix/hook/just/build metadata,
upstream files and GPL license. This fork had no standalone icon or locale
directory. Cross-shell session startup and panel resources remain OS-owned.
The two configuration/util crates remain private product implementation.
The OS shell instead consumes its own generic presentation/preferences
contract; it does not compile either App crate. The App prepares bounded
text runs and decoded RGBA8 pixels/symbolic alpha masks, with no encoded
image, theme lookup request or host file path in the new records. Image
preparation and theme-resource selection remain App-owned. The panel's
512-per-dimension/1-MiB decoded limit is independent of compressed input size;
external SVG resources and excessive source geometry are explicit errors.
The same existing presentation-mute preference is exposed over the private
connection without moving its stored value or changing OS DND policy.
The legacy private interface remains available to compatibility fixtures. New hosts
require presentation v1 and surface missing/incompatible or excessive
projections as errors, rather than reading App configuration as a fallback.

## Legacy `notify` 0.2 compatibility

`apps/notify` now owns both MCP-only commands and the same human CLI aliases:
`yu app notify send MESSAGE [--urgent]` and `yu app notify list [--limit N]`.
Send runs `notify-send` against `org.freedesktop.Notifications` on the
desktop user's session bus.

- `notify.send(message, urgent=false)` requires the existing `ui.notify` Wild
  grant. Urgent maps to freedesktop `critical` urgency, otherwise `normal`.
- Send returns `{id,message,urgent,timestamp}` with a `notif-...` id and a UTC
  timestamp to seconds, and appends that record to `sent.jsonl` in the App's
  data directory.
- `notify.list(limit=20)` independently requires `data.inbox.read` Wild and
  returns `{notifications,total}` from `sent.jsonl`, newest first.
- Native post/close remain native-only; neither identity gains the other's
  actions or grants.

**Historical JSON is preserved in place, not imported.** The old
`notifications.json` is not read, rewritten, deleted, moved, re-owned, chmodded,
dual-written, backfilled or replayed, even if malformed or obsolete.
It is explicitly excluded from new lists. No archive browser or importer is
added, and failures are MCP errors, never an empty-list fallback.
Only new `sent.jsonl` records are listed.

The old filename was relative to the actual launcher `YUOS_DATA_DIR`, not
universally `/var/lib/yuos`: a worker gets `<data-root>/apps/notify`, ordinarily
under `~/.local/share/yuos` or a configured owner root; an App service Host uses
its private `<host-control>/data` root before partitioning. Older unpartitioned
files may remain directly under their original root. The OS no longer
automatically moves notify's old file at launch. This transition never searches
these locations or extends the ordinary lifetime of ephemeral Host namespaces.

See [MODULE.md](MODULE.md) for exact tests and [PROVENANCE.md](PROVENANCE.md) for
origins. Source ownership and new service persistence do not merge old history,
identities, settings or grants. Headless tests do not establish interactive
visual/full-image acceptance.
