# Settings Product

Own `accessibility-manager`'s five MCP tools, `audio-manager`'s ten audio tools,
`bluetooth-manager`'s twelve device-lifecycle tools, `camera-manager`'s
two discovery/capture tools, `display-manager`'s ten output/backlight tools,
`desktop-manager`'s four window-management tools and `location-manager`'s
two location/timezone tools, plus `network-manager`'s eleven network tools,
`power-manager`'s seven status/power tools and `printer-manager`'s five
discovery/queue/printing tools, and `user-manager`'s twelve identity tools.
All eleven management App sources assigned to Settings have moved.
The complete native `yuos-settings` workspace, UI, MCP and resources also live
here, retaining its separate twelfth identity and original default pages.
Native presentation uses App-local Noto Sans SC text presets, compact category
navigation and hairline-grouped sections on the normal page background. The Appearance page keeps its existing
theme, roundness and density messages behind the compact controls. These
presentation choices do not write owner preferences or add device authority;
all settings still use their existing authenticated clients and error states.
The native Settings window runs as the logged-in user and, like upstream COSMIC
Settings, talks directly to the standard services; polkit authorizes privileged
changes for the local active session. Desktop preferences are the user's own
cosmic-config files (`com.yuos.*` IDs). Network, Wi-Fi and VPN use
NetworkManager over D-Bus with the NetworkManager secret agent for password
prompts; adding or editing a profile opens `nm-connection-editor`, and VPN
import, username and fallback-cipher changes use `nmcli`. Bluetooth uses BlueZ
(`org.bluez`) and starts `bluetooth.service` with `systemctl`. Sound uses
PipeWire. Power reads UPower, sets profiles through power-profiles-daemon (or
system76-power), and saves AC/battery lid-close and power-button choices in `com.yuos.Idle`;
the Hyprland session config performs the selected action. Accessibility uses AT-SPI, the
COSMIC accessibility Wayland protocol and the Settings Daemon config. Date,
time zone and NTP use
timedated; locale and the login keyboard layout use localed; the per-user
language uses AccountsService; the hostname uses hostnamed. Users use
AccountsService with the `org.freedesktop.accounts.user-administration` polkit
action. Displays read `hyprctl -j monitors all` and apply `hyprctl keyword
monitor` rules (runtime only); the scale/resolution confirmation dialog reverts
with the previous rule. Automatic theme switching uses the location portal.
File choosers use the xdg-desktop-portal; selected files are read and written
with ordinary file APIs. Errors show the service's own D-Bus/CLI error text.

The OS-started system Settings window changes lasting App choices through the
private GUI broker. The Applications page shows only choices the OS supports,
binds changes to the displayed App revision, and reloads the actual state
after a change. The shared MCP client cannot submit these owner decisions.
Exact secret and icon-file authority remain separate requirements.

**Sign-in** sets greetd automatic login through `yu __system-settings`
(`yuos-desktop-login`). **System Updates** refreshes and lists updates and
downloads them as a prepared offline update through PackageKit; **Restart and
install** calls PackageKit `Offline.Trigger("reboot")` and logind `Reboot`.
The automatic update/restart policy also uses `yu __system-settings`. These
controls are not exposed through MCP.

**System & accounts → AI Budget** uses the same protected Settings transport
to show the owner's confirmed aggregate App AI usage and edit the monthly
limit in whole units (0 is unlimited). Usage storage, alerts and enforcement
stay in the OS; this page does not change Activity or system Agent budgets
and is not an MCP operation.

**System → Notifications & Focus** uses the protected Settings transport to
edit the owner's notification channels and scheduled quiet hours. Quiet-hour
times are stored and displayed in UTC; durable DND remains separate from
temporary popup mute.

Pages declared through `pages/extra.rs` read live state on entry and apply
each change immediately. Desktop behaviour is written to the shell's
`~/.config/caelestia/shell.json`, which the shell watches.

`yuos-settings --set-wallpaper IMAGE` validates and imports the image into
`~/.local/share/yuos/wallpapers`, registers it in the wallpaper page's custom
images, persists the background choice and updates the shell's watched path.
It exits after applying, without opening Settings. The saved copy is independent
of the original file and duplicate imports reuse the same content-based name.

**Power & battery → Battery** shows capacity health, cycle count and status
from `/sys/class/power_supply`, and sets the shell's low-battery warning level
and charger toasts.

**System → Lock Screen** shows the idle lock time, toggles lock before sleep
and the audio inhibitor in the shell configuration, and locks through logind.

**Desktop → Widgets & Alerts** controls the desktop clock, the volume and
brightness indicator and the shell's status alerts.

**Displays → Night light** writes `~/.config/hypr/yuos-night-light.{json,frag,lua}`, adds one `-- yuos-night-light` loader line to the user `hyprland.lua`, and applies it live with Hyprland IPC `eval`. The Lua script sets `decoration.screen_shader` and checks the 19:00–07:00 schedule every minute.

**System → Storage** lists real disk mounts from `df` (one row per device) and the Trash size, and empties the Trash with `gio trash --empty`.

**System → Printers** lists CUPS queues from `lpstat`, sets the user default printer with `lpoptions -d`, prints the CUPS test page with `lp`, and opens `system-config-printer` to add printers.

**System → Device security** reports Secure Boot (`mokutil --sb-state`), TPM (`/sys/class/tpm`), root disk encryption (`lsblk` crypt layer), AppArmor and kernel lockdown, and checks firmware updates with `fwupdmgr get-updates --json`.

**System → Firewall** generates an inbound-blocking nftables ruleset (optionally allowing SSH and AirDrop on `awdl0`), installs it as `/etc/nftables.conf` with `pkexec`, and enables or disables `nftables.service`. Rows of every generic page now apply off the UI thread, so password prompts do not freeze Settings.

**System → Online Accounts** shows whether Google and Microsoft are connected (`GOOGLE_REFRESH_TOKEN`/`MICROSOFT_REFRESH_TOKEN` in credential namespace `default`). Sign in opens `yuos-term -e yu credential oauth-login <provider>` through Hyprland; Sign out revokes the access and refresh tokens. Open Mail launches Yu Mail for IMAP/SMTP accounts.

**System → Sharing** turns remote login on or off with `pkexec systemctl enable|disable --now ssh` and shows the `ssh user@address` command for each IPv4 address.

**System → Privacy** sets GTK file history (`org.gnome.desktop.privacy` `remember-recent-files` and `recent-files-max-age`) and clears `recently-used.xbel` and the thumbnail cache.

**System → Backup** rsyncs the home folder (excluding cache and Trash) to `Yu OS Backup/<user>` on a mounted external drive, shows the last backup time, runs on demand, and can enable a daily `yuos-backup.timer` systemd user timer.

**Sound → System sounds** turns desktop event sounds and the startup sound on or off; the shell (`services/Sounds.qml`) skips playback while `~/.config/yuos/sounds-off` or `startup-sound-off` exists.

**Accessibility → Motion** has Reduce motion: it writes `~/.config/hypr/yuos-reduce-motion.lua` (`animations.enabled`), loads it from the user `hyprland.lua`, applies it live through Hyprland eval, and sets shell `appearance.anim.durations.scale` to 0.

**Accessibility → Text size** offers 90–150%: it sets shell `appearance.font.scale` (fixed shell text sizes follow it) and GTK `text-scaling-factor`.

**Agent → Decision model** is a separate local model page. The system-launched
Settings window reads, saves, tests and resets the owner's Decision selection
through the closed OS Settings interface. The App does not read the owner's
configuration file or run inference inside the sandbox.

**Agent → Speech to text** uses the OS model catalog. Its installed state
includes model files in the active owner's default user model directory, while
the system-level Remove action is shown only for system-managed models.

| Path | Responsibility |
| --- | --- |
| `apps/accessibility-manager/app.json` | Separate observation/control scopes and closed toggle/filter choices |
| `apps/accessibility-manager/main.py` | AT-SPI `org.a11y.Status` + Orca screen reader, Hyprland `cursor:zoom_factor` magnifier and `decoration:screen_shader` invert/color filters |
| `apps/accessibility-manager/server.py` | Direct SDK MCP handlers |
| `apps/accessibility-manager/test_main.py` | Manifest scopes and SDK tool discovery |
| `apps/audio-manager/app.json` | Separate audio observation, output, microphone and media-route scopes |
| `apps/audio-manager/main.py`, `server.py` | Direct `wpctl`/`pw-dump`/`pw-cli` PipeWire control and SDK MCP handlers |
| `apps/audio-manager/test_main.py` | SDK tool discovery |
| `apps/bluetooth-manager/app.json` | Observation/control scopes, scan default and pairing contracts |
| `apps/bluetooth-manager/main.py`, `server.py` | BlueZ over system D-Bus (`busctl`), `bluetoothctl` discovery and SDK handlers; pairing uses the session's BlueZ agent |
| `apps/bluetooth-manager/test_main.py` | Manifest/handler alignment |
| `apps/camera-manager/app.json` | Separate observation, camera capture and exact destination write scopes |
| `apps/camera-manager/main.py`, `server.py` | PipeWire camera inventory (`pw-dump`), `ffmpeg` V4L2 still capture and SDK handlers |
| `apps/camera-manager/test_main.py` | Manifest scopes and SDK tool discovery |
| `apps/display-manager/app.json` | Observation/manage scopes, exact layout-read scope and explicit confirmation |
| `apps/display-manager/main.py`, `server.py` | Hyprland `hyprctl` monitor rules, logind `SetBrightness`, per-user backup tokens and SDK handlers |
| `apps/display-manager/test_main.py` | Manifest/handler alignment |
| `apps/desktop-manager/app.json` | Separate desktop observation, window control and exact AppID launch grants |
| `apps/desktop-manager/main.py`, `server.py` | Hyprland `hyprctl` clients/dispatch, `gtk-launch` relaunch and SDK handlers |
| `apps/desktop-manager/test_main.py` | Manifest scopes |
| `apps/location-manager/app.json` | Existing location grant, five accuracy choices and city default |
| `apps/location-manager/main.py`, `server.py` | GeoClue2 fixes via its `where-am-i` client, offline `zone1970.tab` timezone suggestion and SDK handlers |
| `apps/location-manager/test_main.py` | Manifest accuracy/grant and SDK tool discovery |
| `apps/network-manager/app.json` | Separate observation/Wi-Fi/VPN/airplane scopes and conditional exact secret grant |
| `apps/network-manager/main.py`, `server.py` | Direct `nmcli` NetworkManager control; credential references resolved through the Yu OS secret store |
| `apps/network-manager/test_main.py` | SDK tool discovery |
| `apps/power-manager/app.json` | Separate power observation and critical system power grant; explicit true confirmation |
| `apps/power-manager/main.py`, `server.py` | `upower --dump` status, `systemctl` logind power actions and SDK handlers |
| `apps/power-manager/test_main.py` | Manifest confirmation/scopes and SDK tool discovery |
| `apps/printer-manager/app.json` | Separate discovery/queue/print/control grants and exact source-file read scope |
| `apps/printer-manager/main.py`, `server.py` | CUPS `lpstat`/`lpoptions`/`lp`/`cancel` and SDK handlers |
| `apps/printer-manager/test_main.py` | Manifest scopes and cancel confirmation |
| `apps/user-manager/app.json` | Separate identity observation/manage grants and exact password credential read |
| `apps/user-manager/main.py`, `server.py` | AccountsService over D-Bus (`busctl`), `pkexec` shadow-utils for groups and SDK handlers; passwords come from credential references |
| `apps/user-manager/test_main.py` | Manifest needs and handler signatures |
| `package.json` | Product-owned staging and test inputs |
| `native/yuos-settings/` | Entire independent GPL workspace, lock, all page/subscription crates and resource/config/translation inputs |
| `native/yuos-settings/yuos-settings/src/mcp.rs` | Static page catalog/search and `settings.open`, which starts `/usr/bin/yuos-settings <page>` |
| `native/yuos-settings/yuos-settings/src/permissions.rs`, `src/pages/applications/permissions.rs` | OS permission client and Applications UI for lasting owner choices |
| `native/yuos-settings/yuos-settings/src/pages/time/`, `src/pages/system/about.rs` | timedated, localed, AccountsService language and hostnamed |
| `native/yuos-settings/yuos-settings/src/pages/system/users/`, `src/pages/system/machine.rs` | AccountsService users and automatic login; PackageKit updates |
| `native/yuos-settings/yuos-settings/src/pages/system/notifications.rs` | Owner-scoped notification channels and scheduled quiet hours |
| `native/yuos-settings/subscriptions/network-manager/`, `yuos-settings/src/pages/networking/` | NetworkManager D-Bus, secret agent, `nm-connection-editor` and `nmcli` |
| `native/yuos-settings/subscriptions/bluetooth/`, `yuos-settings/src/pages/bluetooth/` | BlueZ D-Bus and `bluetooth.service` |
| `native/yuos-settings/yuos-settings/src/pages/power/backend/`, `src/subscription/daytime.rs` | UPower, power-profiles-daemon/system76-power and the location portal |
| `native/yuos-settings/yuos-settings/src/display_settings.rs`, `src/pages/display/` | Hyprland `hyprctl` monitor list and rules |
| `native/yuos-settings/yuos-settings/src/owner_config.rs` | The user's cosmic-config with the `com.yuos.*` config IDs |
| `native/yuos-settings/yuos-settings/src/yuos_glue.rs` | Ask Yu launches for the current page or search |
| `native/test_build.py`, `native/test_process.py` | Workspace/default graph, installed resources, authenticated stdio MCP and clean-environment native permission client |

Preserve the installed App identity. Status requires `sys.observe` scope
`accessibility`; mutations require `ui.accessibility` scope `control`.
The App runs as the desktop user: the screen reader sets AT-SPI
`org.a11y.Status.ScreenReaderEnabled` and starts/stops Orca, the magnifier sets
Hyprland `cursor:zoom_factor`, and invert/color filters write one screen shader
under the App data directory and apply it with `hyprctl keyword`.

`audio-manager` keeps its separate installed identity. Status uses
`sys.observe:audio`, output controls use `device.audio:output`, input controls
use `device.microphone:input`, and defaults/routes/profiles use
`device.media-route:pipewire`. The App talks to the user's PipeWire session
directly: `pw-dump` for status, `wpctl` for volume/mute/default/profile and
`pw-cli set-param ... Route` for routes.

`bluetooth-manager` retains `sys.observe:bluetooth` for status and
`device.bluetooth:control` for device operations. It calls BlueZ on the system
bus with `busctl` and keeps one `bluetoothctl` session open for bounded scans.
`pair` completes synchronously; PIN/passkey prompts go to the session's BlueZ
agent, so `pair-status`/`pair-respond`/`pair-cancel` report that no separate
pairing session exists.

`camera-manager` retains `sys.observe:camera` for status. Capture requires both
`device.camera:capture` and `fs.write` on the exact canonical new destination.
The App lists PipeWire `Video/Source` nodes, matches node id and serial, and
captures one frame from the node's V4L2 device with `ffmpeg -n` (never
overwriting).

`display-manager` retains `sys.observe:display` and `device.display:manage`.
Applying a layout also requires `fs.read` on its exact canonical source path.
Apply/restore require explicit confirmation. Outputs are Hyprland monitor
rules applied with `hyprctl keyword monitor`; layout files contain
`monitor = ...` lines. Backlight changes use logind `Session.SetBrightness`.
Every change first saves the previous rules/brightness under a backup token in
the App data directory, which `restore` re-applies.

`desktop-manager` retains `sys.observe:desktop` for listing and
`desktop.window:control` for focus/close/restart. Restart also requires
`desktop.launch` for the exact compositor AppID. Windows come from
`hyprctl -j clients` and are focused/closed with `hyprctl dispatch`; restart
closes the AppID's windows and relaunches it with `gtk-launch`.

`location-manager` keeps the existing `device.location` Wild-scope grant for
both queries, its five accuracy choices and the `city` default. Fixes come
from GeoClue2 through its `where-am-i` client as the desktop user; timezone
suggestions pick the nearest `zone1970.tab` zone offline and do not change the
system timezone.

`network-manager` preserves `sys.observe:network` and separate `net.manage`
scopes for `wifi`, `vpn` and `airplane`. Wi-Fi credentials are optional references
requiring exact `secret.read`; the App loads the password from the Yu OS
secret store and passes it to `nmcli`. All NetworkManager calls run as the
desktop user through `nmcli`; polkit authorizes privileged changes.

`power-manager` retains `sys.observe:power` for status and the existing
`sys.power` Wild-scope grant for six machine-wide actions. Each action requires
the exact boolean `confirm=true`. Status parses `upower --dump`; actions run
`systemctl <action>` so logind and polkit decide. Product tests never issue real
sleep, reboot or shutdown calls.

`printer-manager` retains `sys.observe:printing` for discovery/capabilities
and separate `device.printer` scopes for queue observation, printing and
control. Printing also requires `fs.read` on the exact canonical source;
cancellation requires explicit confirmation. The App runs the CUPS client tools
(`lpstat`, `lpoptions`, `lp`, `cancel`) as the desktop user; CUPS enforces job
ownership. Tests do not submit or cancel real jobs.

`user-manager` retains `sys.observe:identities` for status and
`sys.identity:manage` for mutations. Password changes also require exact
`secret.read` authority on a credential reference. Accounts go through
AccountsService (`CreateUser`, `DeleteUser`, `SetLocked`, `SetShell`,
`SetPassword` with an `openssl passwd -6` hash); groups use `pkexec`
`groupadd`/`groupdel`/`gpasswd`/`usermod`. Deletion retains home directories;
there are no identity backups, so `restore` reports that. Tests do not change
real users, groups or passwords.

Settings organizes interfaces, not a union of authority. Each provider must
retain its own App identity, scope checks and consent boundary. Apps do not
call one another. Native MCP preserves `settings.list_pages`, `settings.search`
and `settings.open`. The first two require no device authority; opening starts
the installed `/usr/bin/yuos-settings` launcher with the page as its argument.
Optional page ids are checked against the native CLI's page commands first,
including its existing magnifier and dock/panel-applet pages.

Four new manifest-authoritative tools are `settings.permissions_list`,
`settings.permissions_show`, `settings.permissions_request` and
`settings.permissions_revoke`. They require only `sys.permissions:manage`.
The Applications UI and MCP use the same OS service; identity comes from the
authenticated broker session, never MCP metadata or user-provided owner
fields. Neither client invokes the privileged approval helper, offers grant
durations, or imports the OS review presenter.
Permission clients explicitly select `/usr/local/bin/yu`
through the SDK's shared wire/error transport. A sanitized desktop PATH and absent `YUOS_KERNEL_BIN` are
supported without process-wide environment mutation or another subprocess
implementation.

The OS-started Settings window can save **Always allow** or **Don't allow** for
supported GUI permissions, with no separate review dialog. It sends the shown
revision to the OS, which stores the choice for this owner and checks retirement
of the affected App. The page then reloads the actual state. The saved choice
is used on a later direct launch, not as a reusable execution grant or a way to
expand the verified manifest. Launch with the new setting by reopening the App.
Argument-bound access and sensitive or unsupported scopes are not offered as
lasting choices. Cancellation discards stale results; an in-flight change
may still complete, so refresh before retrying.

MCP cannot submit those direct Settings choices. The existing MCP restoration
request remains pending until it is reviewed through the OS. Its policy
receipt only removes a deny gate; it cannot be redeemed as execution authority.

Installed Desktop depends directly on `yuos-core`, which supplies the OS
permission-management service without a separate virtual package. Source development against an older service fails visibly, without
raw socket/file authority or a silent success fallback. No live device/user
state or independent manager grants are migrated.

The GUI's optional declarations remain independent of MCP and the eleven
management identities. The keyboard page writes the user's compositor
`xkb_config`; a separate explicit action sets the system/login layout through
localed `SetX11Keyboard`.

Privileged changes are authorized by polkit for the local active session:
`org.freedesktop.NetworkManager.network-control`,
`org.freedesktop.NetworkManager.enable-disable-wifi`,
`org.freedesktop.NetworkManager.settings.modify.system`/`.own`,
`org.bluez` device operations, `org.freedesktop.systemd1.manage-units` and
`manage-unit-files` (Bluetooth service), `org.freedesktop.timedate1.set-timezone`,
`set-ntp`, `org.freedesktop.locale1.set-locale`, `set-keyboard`,
`org.freedesktop.hostname1.set-static-hostname`,
`org.freedesktop.accounts.user-administration`,
`org.freedesktop.accounts.change-own-user-data`,
`org.freedesktop.accounts.set-login-option`,
`net.hadess.PowerProfiles.switch-profile`,
`org.freedesktop.packagekit.system-sources-refresh`,
`org.freedesktop.packagekit.system-update`,
`org.freedesktop.packagekit.trigger-offline-update` and
`org.freedesktop.login1.reboot`.

OS `desktop/initial-setup/src/page/user.rs` still requests
`com.yuos.Settings.Users.Admin` for first-boot account setup; that policy
belongs to the OS initial-setup component. Product install/uninstall and Debian
delivery contain no polkit file; the complete-payload validator still rejects
any App-supplied replacement.

Focused Rust tests include `pages::time::region`, `pages::power::backend` and
`pages::display` in the independent `yuos-settings` binary package. Run
`python3 tools/native_build.py settings test`; preparation uses the checked-in
`yuos-sdk/rust` and `shared/rust/toolkit`. Do not combine upstream native
packages or import an OS tree.

```bash
python3 tools/test.py settings
python3 tools/stage.py settings --root build/settings-stage
python3 tools/native_build.py settings test
python3 tools/native_build.py settings build
python3 products/settings/native/test_process.py
```

Tests use synthetic broker responses and do not change device state or capture images.
Native builds require the normal toolkit libraries plus PipeWire, PulseAudio,
xkbregistry, libclang and gettext development inputs. Native process tests use
`just` and Bubblewrap for scratch installation and an isolated synthetic broker.
The process fixture accepts `--build-root` and `--target-dir` for an explicitly
prepared native candidate and its matching isolated Cargo output under `build/`.
These are fixture inputs only: they neither change the repository SDK nor
authorize an unpublished SDK for production release. Candidate process checks
do not approve the existing polkit payload or establish live Wayland acceptance.

`native_payload` selects one real `bin/yuos-settings` for signed primary
and MCP entrypoints. The compatibility command uses the existing common Host;
page selectors remain arguments, not executable paths or authority.
The native parser removes one leading `--gui` only in SDK-observed GUI mode,
then retains the existing Clap pages, help/version, errors and OS-string theme
paths. Help/version and parser errors exit before GUI localization/resource
initialization; no debug-source resource mount is needed to parse them.
MCP dispatch remains first. This does not create a GUI operation key or
acquire any missing launch authority.
The focused parser filter is `native_gui_argv_` in the binary's `test/unit/main.rs`.
The original installer's polkit rules/actions remain rejected before output,
never stripped or exempted. Signed ELF/resource fixtures are separate
from that complete-package gate and actual GUI/provider admission; see
[native payloads](../../docs/native-payloads.md).

## Desktop widgets

Desktop widgets: `network-manager` `status` (active connections, Wi-Fi
toggle), `bluetooth-manager` `devices` (paired devices, power toggle),
`power-manager` `battery` (charge, sleep) and `audio-manager` `sound` (default
devices and volume, output mute). Each provider is a read-only `*.widget_*`
tool that returns a bounded declarative snapshot that the OS validates and
renders. Widget actions call the App's existing tools with snapshot-supplied
arguments; selecting a widget title opens its matching Settings page.
