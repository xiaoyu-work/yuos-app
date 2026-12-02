# Capture Product

| Path | Responsibility |
| --- | --- |
| `apps/yuos-screenshot/app.json` | One MCP tool, fixed native identity and separate screen/output grants |
| `web/` | English and Simplified Chinese Host views for a new non-interactive capture and the latest 20 completed responses on that page |
| `native/yuos-screenshot/src/main.rs` | Original interactive/modal/notify CLI: xdg-desktop-portal Screenshot via ashpd, save into Pictures, `org.freedesktop.Notifications` Notify |
| `native/yuos-screenshot/src/mcp.rs` | MCP tool: Yu OS permission check, then the same non-interactive portal capture |
| `native/yuos-screenshot/src/localize.rs` | Original embedded notifications in 72 locales |
| `native/yuos-screenshot/test/unit/` | CLI, argument validation and localization regressions |
| `native/yuos-screenshot/test/support/portal.rs` | Fixture-only private D-Bus portal; no display or live capture |
| `native/test_process.py` | Real installed resources/binary and MCP argument/permission errors, with no user bus |
| `package.json` | Descriptor/native source, fixture example and process-test declarations |

The original standalone ashpd/zbus/Tokio graph, release profile and lock remain
independent of the shell toolkit. This crate has no libcosmic renderer,
file-chooser dependency, bundled font or optional Cargo feature to substitute.
SDK bindings come from the checked-in `yuos-sdk/rust`.
Generated inputs belong under `build/capture-native`, not another checkout.

The Web interface uses the browser's language and inherits the Host theme.
Its mode tiles do not enable region, window or clipboard capture. It calls
the existing screenshot tool exactly once per submission, with the portal
modal preference and, if supplied, an authorized absolute output directory.
The view does not manage native window controls, request additional grants,
preview files, or persist response history.

Like upstream COSMIC Screenshot, the App runs as the logged-in user and asks
xdg-desktop-portal (`org.freedesktop.portal.Screenshot`) for the image. The
interactive CLI keeps the portal's own destination/clipboard choice. The
non-interactive CLI and MCP request a non-interactive portal screenshot and
move it into the chosen directory (default: XDG Pictures) as
`Screenshot_<date>.png`. `--notify` calls `org.freedesktop.Notifications.Notify`
on the session bus with the original localized text, icon, transient hint and
five-second timeout. MCP first checks the Yu OS App permissions
`desktop.capture:screen` and `fs.write:<save_dir>`.

From the repository root on Linux/WSL:

```sh
python3 tools/test.py capture
python3 tools/native_build.py capture test
python3 tools/native_build.py capture build
python3 products/capture/native/test_process.py
```

The process runner requires the existing `just` installer and a verified public
platform cache. It installs only into an isolated build fixture and checks MCP
argument and permission errors with a fake `yu` policy reply. Portal capture and
notifications need a real desktop session.
The process runner also accepts `--binary <built-binary> --source <native-inputs>`
to exercise an OS-composed build from the same immutable source.

The native payload binds both declared surfaces to real
`bin/yuos-screenshot`, retaining resources/licenses. Its compatibility
command enters `yu app yuos-screenshot --gui`, never the ELF directly.
The native Clap parser consumes one leading Host selector only in GUI mode,
preserving its original defaults, boolean/value syntax, save-path bytes,
help/version, errors and MCP-first ordering. CLI early exits precede localization;
MCP retains its existing localization initialization. The focused parser filter is
`native_gui_argv_` in `test/unit/main.rs`.
This does not establish physical portal/display, installed-package or whole
native acceptance; see [native payloads](../../docs/native-payloads.md).
