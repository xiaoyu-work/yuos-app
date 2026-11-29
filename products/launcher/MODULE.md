# Launcher Product

Own the Python `launcher` App's five MCP tools and the complete native
`yuos-launcher` executable, UI, four-tool MCP surface and build/resources.

| Path | Responsibility |
| --- | --- |
| `apps/launcher/app.json` | Catalog read grants, exact AppID/file launch grants and process observation |
| `apps/launcher/main.py` | XDG desktop catalog, localized search, typed launch requests and recent-file handling |
| `apps/launcher/server.py` | Direct SDK list/find/open/recent/is-running handlers |
| `apps/launcher/test_main.py` | Desktop parsing, scopes, URI/path safety, broker errors, recent state and SDK dispatch |
| `apps/yuos-launcher/` | Signed native identity, permissions and authenticated adapter contracts |
| `native/yuos-launcher/` | Complete GPL UI, compiled-in MCP adapter, upstream packaging/resources and Rust tests |
| `native/yuos-launcher/src/argparse.rs`, `native/yuos-launcher/test/unit/argparse.rs` | Native subcommands, bounded Host GUI selector adaptation and parser regressions |
| `native/PROVENANCE.md` | Source origin, license and shared OS backend ownership |
| `package.json` | Product-owned staging and test inputs |

Preserve installed identity, XDG precedence, localization and visibility.
Open accepts bounded absolute non-file URIs and canonical existing local files;
it sends only AppID/URIs to `yu __desktop launch`, never raw Exec commands.
The OS checks App identity, exact launch/file authority, desktop session and
user environment before launching. Opening a native desktop program is not
calling another App's business/MCP interface.

Catalog reads retain declared filesystem scopes; is-running retains
`proc.observe` Wild authority. Recent history retains its existing locked,
atomic `YUOS_DATA_DIR/launcher/recent.jsonl` layout. No runtime state is copied.
The isolated App Host data directory is not automatically shared shell history;
native catalog/history integration must be explicit. No writable OS state
mounts or additional grants are introduced.

The native MCP process embeds the canonical product implementation
(`apps/launcher/main.py`) at compile time and serves it through the Python SDK,
not an App intercall or mutable helper script. Its fixed isolated interpreter
imports packaged OS SDK/runtime and App-owned common libraries from
`/usr/lib/yuos/python`; the host's identity,
authenticated transport and per-App data directory are preserved. Both MCP
surfaces reuse catalog, launch validation and recent-file logic, without
merging grants or data partitions. Native extras preserve order, accepting
bounded absolute non-file URIs and canonical existing files with exact read
authority, never unchecked Exec arguments.

The on-screen UI uses the OS-owned launcher backend service and shared
restyled toolkit. The managed default UI sends each selected desktop entry
ID to the OS desktop menu gate, not to the entry's raw `Exec` command. The
OS checks the signed target and the origin of this Launcher window. The
backend's catalog/history is not unified with the product MCP backend;
no shell history or user state is migrated.
The coordinated 0.2.1 GUI declaration separately requests the high-risk
`ui.panel` capability for its Layer-shell overlay. It needs protected owner
approval and is never inherited by MCP tools. It grants no catalog/history,
application-launch, clipboard or global-input authority. Backend/resource
admission remains an independent installed-runtime prerequisite.
The native package explicitly depends on the `yuos-core`-provided
`yuos-launcher-backend-v2 (>= 1)`. The unprivileged backend, original plugin
manifests, scripts and licenses remain OS-owned and no longer require Desktop
ownership. The IPC client executes only the private backend
`/usr/lib/yuos/launcher/pop-launcher`, without PATH lookup, so upstream
`pop-launcher` installed by another desktop is never started. Distribution
plugins and scripts live under `/usr/lib/yuos/launcher/{plugins,scripts}`;
user and administrator directories remain `~/.local/share/pop-launcher` and
`/etc/pop-launcher`. Older Launcher packages that require the v1 interface
cannot be installed with a `yuos-core` package that provides only v2. Availability is not authority: catalog/history, launch and overlay
resources still require their own normal App grants and controlled admission.

For a managed GUI launch, the existing SDK mode hint selects direct toolkit
startup and opens the original palette without session-bus activation or the
legacy hidden dummy surface. Input/AltTab activation shares the same command
handling as the legacy single-instance path. Closing the managed palette exits
its process for normal `yuosd` retirement; ordinary desktop CLI startup keeps
its original background/single-instance behavior. The hint supplies no
authority, and source/build checks do not establish installed GUI acceptance.

```bash
python3 tools/test.py launcher
python3 tools/stage.py launcher --root build/launcher-stage
python3 tools/native_build.py launcher test
python3 tools/native_build.py launcher build
python3 products/launcher/native/test_process.py
```

Tests use temporary desktop entries/history and synthetic process/broker replies;
no GUI program is launched.
The last command needs Linux bubblewrap and exercises the actual executable
with installed-layout SDK imports, an authenticated fixture transport and fake
policy/launch services. It never uses live desktop entries or user history.

`native_payload` prepares the real `bin/yuos-launcher` as the shared signed
GUI/MCP entry, without moving the OS launcher backend or common Python support.
The installed `yuos-launcher` command enters `yu app yuos-launcher --gui`; this does not
grant desktop transport, catalog/history access or activate resources. See
[native payloads](../../docs/native-payloads.md).

`yuos-app-launcher-desktop` delivers the signed `yuos-launcher` App.
`com.yuos.Launcher` is its desktop entry; the separate `launcher` App has
its own grants and private data.

After the existing MCP dispatch, the native parser uses the App-owned
`yuos-app-gui-argv` library to remove one exact `--gui` at argv[1] only when the
versioned SDK reports GUI mode. All remaining arguments go through the original
Clap grammar, including `input -- --gui`. Direct CLI errors, help/version,
single-instance command serialization and authenticated session state are unchanged.
