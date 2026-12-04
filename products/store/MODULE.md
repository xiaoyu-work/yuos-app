# Yu OS Store Product

Own the `pkg` App's thirteen existing CLI operations and matching MCP adapter,
and the complete native `yuos-store` fork, including Flatpak/PackageKit UI,
translations, assets, original Cargo graph and `flathub-stats` workspace member.

| Path | Responsibility |
| --- | --- |
| `apps/pkg/app.json` | CLI/MCP arguments and existing package/observation capabilities |
| `apps/pkg/main.py` | `apt-cache`/`dpkg-query` reads as the user; PackageKit (`pkcon`) install/remove/upgrade/refresh; `pkexec` purge/hold |
| `apps/pkg/server.py` | Runtime adapter from manifest operations to SDK MCP |
| `apps/pkg/test_main.py` | Search arguments, package-name validation and all MCP operation routes |
| `package.json` | Product-owned staging and test inputs |
| `apps/yuos-store/app.json` | Four native MCP tools and GUI-only optional `ai.chat` |
| `native/yuos-store/src/mcp.rs` | Three package queries (via the embedded `pkg` backend) and Store activation via `gtk4-launch` |
| `native/yuos-store/src/argparse.rs`, `native/yuos-store/test/unit/argparse.rs` | Native search/helper arguments, bounded Host GUI selector adaptation and parser regressions |
| `native/yuos-store/src/product.rs`, `product_bridge.py` | Embedded `pkg` search/show/list (APT read directly as the user), Yu App catalog query and desktop-entry activation |
| `native/yuos-store/src/yuos_apps.rs` | Yu Apps navigation, official release versions, Root source refresh on open/check and exact install/update actions |
| `native/yuos-store/src/ask_yu.rs` | In-app chat and bounded read-only catalog search through the SDK; no system Agent tasks |
| `native/yuos-store/src/backend/{packagekit,flatpak}.rs` | Upstream COSMIC Store backends: PackageKit D-Bus and libflatpak, run as the user |
| `native/yuos-store/src/package.rs` | Yu App install/update handoff to Yu OS, status and read-only recovery |
| `native/test_process.py` | Real binary/resource installation and authenticated synthetic stdio fixture |

Preserve the installed `pkg` identity and existing permissions. `pkg` runs as
the logged-in user: search/show/list/has read `apt-cache`, `dpkg-query` and
`PATH` directly; need/remove/upgrade/install-version/update/upgrade-all call
PackageKit through `pkcon` (polkit `org.freedesktop.packagekit.package-install`,
`package-remove`, `system-update`, `system-sources-refresh`). PackageKit has no
purge or hold transaction, so purge/hold/unhold run `pkexec apt-get purge` /
`pkexec apt-mark` (polkit `org.freedesktop.policykit.exec`). Tool errors are
returned unchanged. Product code never invokes another App, and the GUI must
not gain authority by forwarding through `pkg`.

Native Store Yu App installs use the retained Root handoff contract. `accepted`
means only that Root saved the request, not that any package was installed,
removed or restored. Root may retire affected Apps, including this caller.
Root derives a payload/dependency impact closure rather than stopping
every installed App by default. If helper, trigger or shared-runtime effects
cannot be bounded, the existing protected OS review channel must separately
confirm the all-App stop for the exact plan and impact before any such stop.
Neither Critical package permission, an App-install review nor a client flag
supplies that confirmation. The owner uses `yu package-transactions [request-id]` or
`--invocation <id>` outside the affected App to inspect completion. `--recover`
performs read-only outcome reconciliation and never replays APT. General
package permission does not confirm App deliveries. Query/search and index/hold
metadata operations retain their existing behavior. Older clients/brokers must refuse the handoff marker
or typed correlation field, rather than fall back to an uncoordinated installer.

```bash
python3 tools/test.py store
python3 tools/stage.py store --root build/store-stage
python3 tools/native_build.py store test
python3 tools/native_build.py store build
python3 products/store/native/test_process.py
```

Tests do not install or remove software.
Native MCP `store.search` / `store.installed` / `store.show` run the embedded
`pkg` backend, which reads `apt-cache` / `dpkg-query` directly as the user.
`store.open` checks `proc.spawn:yuos-store` and launches the `com.yuos.Store`
desktop entry with `gtk4-launch` (optionally `apt://<name>`); New Window does
the same.

The GUI uses the upstream COSMIC Store backends as the logged-in user:
PackageKit over D-Bus (`org.freedesktop.PackageKit`) for the Debian catalog
(AppStream files read directly), installed/updates queries, cache refresh and
install/remove/update transactions, and libflatpak for Flatpak remotes.
PackageKit asks polkit (`org.freedesktop.packagekit.package-install`,
`package-remove`, `system-update`, `system-sources-refresh`); Flatpak uses its
own system helper polkit actions for the system installation. Errors from
PackageKit/Flatpak are shown directly. Yu App packages are hidden from the
PackageKit views; Yu Apps install and update only through Yu OS (below).

For Yu App installs, the client saves intent/correlation in its own authenticated `YUOS_DATA_DIR`
before dispatch, and reopens cached intents as **unconfirmed**, never as cached
success. A resumed intent can request OS review only, without spending decisions
or replaying effects. Root terminal reconciliation may trim this local pending
bookkeeping, but the OS retains the actual transaction evidence.
Accepted requests appear as handed off, not Installed/Removed; Root
may stop Store itself. Check OS status and read-only recovery are explicit,
bounded requests, not a GUI-blocked wait or an automatic mutation retry.
Their standard action buttons use a full-width vertical stack inside the
scrollable context drawer, so the exact-request continuation and read-only
recovery labels remain visible in narrow windows. Layout supplies no permission
or package-completion evidence.
Recovery itself is retained by Root before returning so it cannot wait on
publication while the controller waits for this GUI provider to retire.
Only a matching authenticated Root `applied` record with confirmed completion
can report applied; even the codec helper cannot turn acceptance into success.
Unknown `/usr` readers still require the separate protected global-impact
review in top-level OS Approvals (`yu agent serve --open`). The same Root
controller still refuses changes to the active `yuos-core` package.

**Yu Apps** uses the signed `yuos-app` catalog for the native architecture.
For an authorized owner, clicking **Install** or **Update** confirms the exact
signed version without a second App or permission dialog. It neither installs
a snapshot nor grants standing App or package permissions. **Linux Apps** uses the existing
localized AppStream views for APT sources (PackageKit) and Flatpak remotes
(libflatpak), as upstream COSMIC Store does.

**Check for updates** refreshes the PackageKit cache and Flatpak metadata, then
reloads the installed and candidate versions and the Yu App catalog.
The Updates view separates Yu App releases from Linux and system updates.
Update All applies to the Linux and system section. Yu App upgrades are selected individually. The Agent
Web Store remains a separate Web-only catalog and does not present Linux packages.

The separate clean-CI Store lane at OS source
`d18c4dc5cba0227662f46a88a4534b70584410c7` verified this App's original
installed-detail/uninstall UI against private signed APT. Exact protected
Critical consent and ordinary continuation input produced one retained,
confirmed applied removal of the package owning the running Store. One real
APT child exited successfully, the native payload disappeared, separate support
remained installed, and checked process/provider/window/PAM retirement and
ordinary-owner read-only recovery outside the App passed. Consent and input delivery alone
were explicitly checked not to change package state.

This closes that bounded genuine GUI self-handoff gate, not complete native
Store acceptance. Controlled catalog icons, codec/archive providers,
installed-data migration, full-image integration and remaining interactive,
resource and hardware acceptance remain separate gates. It does not approve
publication, an SDK freeze or adoption of a new App pin.

The native and product-owned Web Store share neutral light/dark surfaces,
blue capsule actions, a persistent navigation sidebar, editorial panels and
icon-led app rows. Native AppStream details retain the real screenshot carousel
and source/version/license strip. The Web package reader has no screenshot or
rating data, so it does not invent either; its View action opens metadata, not an
installation request. Package review, permission and retained transaction state
remain unchanged. Web capability availability still comes from the authenticated
entry's tools, not the layout or native Store's authority.

The native payload binds GUI and MCP to the real `bin/yuos-store`, preserving
resources and licenses. Its compatibility command enters the existing common
Host rather than invoking the relocated ELF directly. The App-owned
`yuos-app-gui-argv` library removes one exact argv[1] `--gui` only in SDK GUI mode,
after the existing MCP dispatch. Search/URI/codec strings and helper option
values retain their original boundaries; `-- --gui` remains a positional value.
Help still exits successfully, and the unconfigured `--version` still errors.
This parsing adaptation does not enable resource/provider integration. See
[native payloads](../../docs/native-payloads.md).
