# Files Product

Own the Files MCP operations, argument contract, file metadata behavior and
product tests. The OS owns filesystem authority, sandbox mounts and snapshots.

| Path | Responsibility |
| --- | --- |
| `apps/fs/app.json` | Eighteen MCP tools with exact scopes, object resolvers and declarative effect previews |
| `apps/fs/main.py` | Bounded text/binary IO, metadata, search and file operations |
| `apps/fs/file_plans.py` | Private bounded proposals, real diffs, review fingerprints, durable lifecycle and direct atomic apply |
| `apps/fs/server.py` | Direct SDK MCP handlers with authenticated snapshot sessions and structured plan errors |
| `apps/fs/test_main.py`, `apps/fs/test_file_plans.py` | Filesystem, framing, validation, authority and staged-change regressions |
| `apps/docs/app.json` | Four document MCP tools with unchanged Recoll and filesystem scopes |
| `apps/docs/main.py`, `apps/docs/server.py` | Owner-scoped Recoll queries, indexing, status and configuration |
| `apps/docs/test_main.py` | Canonical owner home, subprocess, config and capability regressions |
| `package.json` | Product-owned App staging and test inputs |
| `apps/yuos-files/` | Seven native MCP tools and authority/staging regressions |
| `native/yuos-files/` | Complete native UI/library and companion executable, original toolkit graph and resources |
| `native/yuos-files/src/cli.rs`, `native/yuos-files/test/unit/cli.rs` | Primary Files argv parsing and path/URI regressions |
| `native/yuos-files/src/yuos_glue/` | Shared product bridge, SDK AI, desktop-entry reveal, macOS Finder-style file/folder Tags (`tags.rs` + `.yuos-meta.json` sync), and native OS Workspace membership/creation (`workspace.rs`) |
| `native/yuos-files/product_bridge.py` | Private compiled-in adapter over canonical filesystem/Recoll/parser libraries |
| `python/yuos_files/document.py` | Named shared descriptor-safe parsing/conversion export, also consumed by the Document Engine capability client |
| `native/test_process.py` | Authenticated real-binary fixture against synthetic OS/model/Recoll services |

The source move preserves `fs` and `docs`, their manifests, runtime behavior
and installed paths. Shared helpers come from `yuos-sdk`.
Files, Editor, and Terminal resolve the same pinned `trash` commit
`a225f753a88e722aeeb27bb2fb00144739911035` from `Byron/trash-rs` after the
original fork became unavailable. Only the source location changes.
No App-to-App calls or duplicated OS services are introduced. Native source
ownership is complete, but the existing UI hot paths, settings and metadata
remain separate from MCP data. GUI mutations inherit their launch session;
they cannot run from the MCP bridge. The existing `fs` MCP mutation snapshots
continue to use the authenticated per-call context, never process environment.
Filesystem search and its tests require the system `ripgrep` package.
Document search uses the fixed system `recollq` and `recollindex` executables;
its unit tests substitute explicit local executable fixtures. The OS still
owns the background index service and supplies canonical `YUOS_OWNER_HOME`.
[`Document Engine`](../../capabilities/document-engine/MODULE.md) declares
`yuos_files` as a library dependency, not an App call. Doc-only staging includes
the export without installing Files Apps; combined staging checks identical
library content instead of copying conflicting trees. Native Files continues
embedding this same source through its existing native asset declaration.

## Reviewed file plans and object metadata

The `fs` MCP entry publishes reported `app:fs` change/proposal events after
successful mutations using the public SDK and a separate exact IPC grant.
Its authenticated call ID distinguishes ordinary mutations; plan IDs supply
stable proposal/apply event keys. Returned artifacts identify files without
reading them or granting access. The native UI's shared filesystem
implementation does not inherit this MCP publication path or grant.

`fs.plan_write`, `fs.plan_show`, `fs.plan_apply` and `fs.plan_prune` are ordinary
manifest-bound MCP tools, also reached through the existing human CLI command
mapping. Like current `fs.write`, preparation requires explicit text `content`
(which may be empty); it never reads the MCP protocol's stdin. No legacy
`operations`, argv dispatcher or native GUI grant is added.

Preparation reads at most 64 KiB of UTF-8 text and saves a private proposal
under `$YUOS_DATA_DIR/file-change-plans/<path-sha256>/`. Files use `0600`,
directories `0700`; storage remains within the existing `fs` owner/App
partition. Each target has at most 64 plans, bounded to a 60–86400-second
lifetime. The real unified diff is UTF-8 bounded to 64 KiB. Preparing a
creation neither creates the target nor requires visibility of its parent.
Show requires fresh target read authority before disclosing cached content.

Apply requires an explicit path, plan UUID, exact review digest and
`confirm=true`. Its baseline binds SHA-256, size, device, inode, full mode and
nanosecond modification/change times. After rechecking normal exact read/write
authority and the baseline, it durably records `applying` before snapshot or
replacement. App-owned shared atomic helpers strictly sync records and their
directory entries. The App then writes the user's file itself: an atomic
temp-file rename preserving the baseline mode, or an exclusive `0600` create
for a new file; an unchanged proposal is not rewritten.
The snapshot receives `current_context().session_id`, never
the persistent service's ambient session. Conflicted, consumed and uncertain
plans cannot replay. Confirmed pruning removes only retired private records,
not target files, live drafts or unresolved outcomes.

`objects.file` resolves the ordinary `stat` command (`fs.stat`), and
`objects.change-plan` resolves `plan_show` (`fs.plan_show`) using path identity
and optional plan UUID revision. The canonical `app://fs/TYPE?id=...` reference
is only identity. Schema-only authenticated declarations do not establish
existence, freshness, truth, authority or an available rollback. Effect and
recovery metadata remain previews; a reported snapshot is not OS rollback
evidence.

This source requires the public SDK `yuos_sdk.objects` reference helpers,
the file-plan wire shape and manifest `objects`/MCP `effects` metadata. Validate with the
checked-in SDK through
[the normal build tooling](../../tools/MODULE.md#local-sdk-development);
publication and pin adoption remain coordinated owner decisions. No sibling
OS import or ambient write fallback is supported.

```bash
python3 tools/test.py files
python3 tools/stage.py files --root build/files-stage
python3 tools/native_build.py files test
python3 tools/native_build.py files build
python3 products/files/native/test_process.py
```

The primary native entry uses shared `yuos-app-gui-argv` and the published
SDK's GUI-launch signal to remove only the leading Host `--gui`, after the
existing MCP dispatch. Direct `--gui` remains a path; `--` is not a delimiter.
Managed GUI launches suppress upstream daemonization so the common Host retains
their actual process lifetime; unmanaged launch flags remain unchanged.

Like upstream COSMIC Files, closing the last window exits once pending
operations are finished; File → Quit and Ctrl+Q close the window.
Native flags, config-gated Recents, file-URL canonicalization and the separate
ordered location/URI vectors are unchanged. Non-UTF-8 native path bytes are
preserved. The `cli::tests::` Rust filter exercises the actual parser with
injected canonicalization and a real local file URL. The auxiliary applet
and GIO examples do not use this adaptation.

`native_payload` binds the default GUI, operations and MCP to the real
`bin/yuos-files`. `desktop.entries.applet` explicitly selects the separate
`bin/yuos-files-applet` with its own literal `--gui` selector, localized name
and filesystem needs. Both are signed executable entries under the same
`yuos-files` identity, owner data and audit; the original separate Cargo
feature/renderer graphs remain unchanged. The compatibility applet command is
only `yu app yuos-files --gui:applet "$@"`; the main command is unchanged.

Each GUI declares only `fs.meta` as a required filesystem need. Content read,
watch, write and delete are separate `desktop.optional_needs`; their acquisition
must remain feature-local rather than preventing initial browsing.
All five filesystem declarations use the generic `owner-path` binding:
`path: "**"` for the main
GUI and `path: "Desktop/**"` for the desktop applet. Root alone resolves these
relative paths from its authenticated owner's home into bounded Path
capabilities. They use ordinary exact-owner approval, including delete;
missing launcher rights are not supplied by an Admin bootstrap or an unbounded
wildcard. Metadata consent is not a content selection or a read/write grant.
Existing legacy wildcard semantics are unchanged.
The desktop applet separately requests the high-risk `ui.panel` capability;
the main Files window does not. This needs protected owner approval and does
not confer clipboard, input, capture or another App's authority.

The main Files sidebar's Applications location presents launchable desktop
entries from the user's XDG data home and system XDG data directories as
symlinks in its generated cache view. It honors desktop-entry shadowing and
hidden flags; dragging an entry exports its `.desktop` URI without moving or
modifying the installed launcher.

Neither GUI inherits MCP AI, memory, process, Recoll or desktop-launch needs.
The binding is not a home mount or an exception to protected-resource checks:
requests covering credential roots may still refuse. A configured desktop
outside the declared owner-relative `Desktop/` tree is not silently added.
Layer-shell admission uses that explicit live `ui.panel` grant, never entry
names or panel metadata. Installed display/resource acceptance remains pending.

GUI Home, built-in user-folder shortcuts and tilde navigation use the public
SDK's owner-home hint instead of the private App-state HOME. Explicit saved
paths remain unchanged. This translates UI locations only: it neither exposes
raw Home nor supplies metadata/content permissions or a selected-resource grant.

The desktop applet is UI-only. The OS owns `org.freedesktop.FileManager1` and
routes same-owner `ShowFolders`, `ShowItems` and `ShowItemProperties` intents
through the authenticated default-GUI Host. The App neither registers the
service nor opens the raw owner bus or spawns another App. The OS fixture
verifies literal arguments, real signed GUI launches, cross-UID refusal before
spawn, private audit and checked PAM/session teardown. That synthetic transport
acceptance does not establish real Files resource access or visual acceptance.

This source consumes the coordinated generic multi-GUI contract for platform
`0.2.1`; the unchanged production `0.2.0` pin does not validate these new
manifest fields. Publication, real artifact adoption, both native builds and
installed Files display/resource/intent acceptance remain separate gates. See
[native payloads](../../docs/native-payloads.md).

## Desktop widgets

The single-image context menu's **Set as Wallpaper** action passes the selected
path to the managed Settings launcher with `--set-wallpaper`. Settings imports
and applies the image without opening a page. Files reports the process result
in a toast; it never writes Settings or desktop-shell state itself.

The `fs` `recent` desktop widget uses read-only `fs.widget_recent`: the eight
most recently modified files under `/workspace`. It returns a bounded
declarative snapshot that the OS validates and renders. Each row links to its
file in the native Files app; opening it still uses the normal GUI filesystem
authority.
