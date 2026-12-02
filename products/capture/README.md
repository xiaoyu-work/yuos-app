# Capture

Capture owns the complete `yuos-screenshot` native portal client, its MCP
surface, translations, icons, desktop entry and original build/debian inputs.
Its installed identities remain `yuos-screenshot` and `com.yuos.Screenshot`.

The original UI is supplied by xdg-desktop-portal's Screenshot interface, not a
libcosmic window inside this crate. Native launch still opens that same
interactive region/window/output chooser, with the same destination/clipboard
choices and optional localized notification (`org.freedesktop.Notifications`).

Non-interactive CLI and MCP request a non-interactive portal screenshot as the
logged-in user and move it into the chosen directory (default: XDG Pictures),
as upstream COSMIC Screenshot does.

MCP requires `desktop.capture:screen` separately from `fs.write:save_dir`;
the new screen grant needs explicit consent and uses the existing Settings
revocation system. It grants neither clipboard access nor generic native
launch. `interactive=true` is human-only and is rejected before any MCP
portal call. The App Host resolves the existing `~/Pictures` default to the
owner's absolute path.

See [MODULE.md](MODULE.md) for commands and [PROVENANCE.md](PROVENANCE.md) for
source/license details. Source relocation does not complete the broader
product/data/visual redesign or establish interactive Wayland acceptance.
