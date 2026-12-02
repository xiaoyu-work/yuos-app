# Media Player Product

| Path | Responsibility |
| --- | --- |
| `apps/yuos-player/app.json` | Seven tools and separate exact observation/control grants |
| `native/yuos-player/src/main.rs` | Native application event loop and authoritative playback state |
| `native/yuos-player/src/{ui,style,menu}.rs` | Folders, now-playing views, docked transport, fullscreen controls, and menus |
| `native/yuos-player/src/argparse.rs`, `native/yuos-player/test/unit/argparse.rs` | Native media/thumbnail arguments, bounded Host GUI selector adaptation and parser regressions |
| `native/yuos-player/src/playback.rs` | Shared native state snapshots and typed UI commands |
| `native/yuos-player/src/mpris_backend.rs` | Original MPRIS implementation, corrected name/Stop/status and live UI publication |
| `native/yuos-player/src/mpris.rs` | Native subscription connecting the MPRIS backend to the existing UI event loop |
| `native/yuos-player/src/mcp.rs` | MCP: Yu OS App permission check, then the running player's MPRIS `org.mpris.MediaPlayer2.Player` on the session bus |
| `native/yuos-player/test/unit/` | Actual backend commands, state/metadata and UI message mapping |
| `native/yuos-player/test/support/mpris.rs` | Fixture-only private bus endpoints and synthetic native state |
| `native/test_process.py` | Installed binary/resources and MCP against the native-MPRIS fixture on a private session bus |
| `package.json` | Descriptor, native inputs, fixture executable and process-test declarations |

The native binary remains a standalone workspace with its original
`iced_video_player` / libcosmic renderer and optional feature graph.
Video uses the original WGPU shader; Tiny Skia cannot paint that primitive.
Release dependencies include the Vulkan loader and Mesa software implementation,
so software rendering does not require a GPU-device grant.
The OS owns authentication, per-owner grants, executable identity, session
selection, dispatch gating, deadlines and audit. Product code imports only
the versioned SDK, not OS providers or other Apps. Native state is projected
from the UI, never a second MCP-only cache.

Like upstream COSMIC Player, the GUI runs as the logged-in user: it publishes
`org.mpris.MediaPlayer2.com.yuos.Player.pid<pid>` on the session bus, opens
media with the xdg-desktop-portal FileChooser (`cosmic::dialog`), reads files
directly, and plays audio through GStreamer's default sink (PipeWire/PulseAudio).
MCP checks `desktop.media.observe:yuos-player` (status) or
`desktop.media.control:yuos-player` (commands), then calls that MPRIS interface
(`Play`, `Pause`, `Stop`, `Next`, `Previous`, `PlayPause`, `PlaybackStatus`,
`Metadata`); errors such as "no Media Player is running" are returned as-is.

Run from the repository root on Linux/WSL:

```sh
python3 tools/test.py media-player
python3 tools/native_build.py media-player test
python3 tools/native_build.py media-player build
python3 products/media-player/native/test_process.py
```

The process fixture requires the existing `just` and `dbus-daemon` tools. It
accepts `--binary <binary> --source <native-inputs>` for an immutable
OS-composed build. Fixtures never open user files, start playback devices, or
connect to a live desktop bus.

`native_payload` selects the real `bin/yuos-player` for GUI/MCP and preserves
the original resources, thumbnailer metadata and licenses. The primary legacy
command enters the common Host; it does not bypass admission for thumbnailing.
After the existing MCP dispatch, the App-owned `yuos-app-gui-argv` library removes
one exact argv[1] `--gui` only in SDK GUI mode. The existing lexer still owns
option values, URL order, local-path canonicalization, warning-and-continue
behavior and help/version exits; no new `--` end-of-options state is added.
Managed GUI launches stay in the foreground for the common Host; unmanaged
daemonization, MCP precedence and thumbnail early exits remain unchanged.
Selectors do not grant thumbnail, media-file or audio authority. Managed
delivery requires the matching OS resources and their actual acceptance;
see [native payloads](../../docs/native-payloads.md).
