# Cosmic Settings

## Yu OS MCP service

The App Host starts `/usr/bin/yuos-settings` with `YUOS_MCP_SERVER=1`.
The informational page tools, `settings.open` (which starts
`/usr/bin/yuos-settings <page>` directly) and four permission tools are declared
in the [product manifest](../../../apps/yuos-settings/app.json); the Rust service
only binds handlers. Applications UI and MCP share the `/usr/local/bin/yu
__app-permissions` SDK client; restoration state and owner/App revocation remain
OS-owned.

## System services

Settings runs as the logged-in user and talks to the standard services
directly, like upstream COSMIC Settings: NetworkManager, BlueZ, PipeWire,
AccountsService, systemd-timedated/localed/hostnamed/logind, UPower,
power-profiles-daemon, PackageKit and Hyprland (`hyprctl`). polkit authorizes
privileged changes. Only Yu OS's own settings (Agent, AI budget, App
permissions and the automatic update policy) go through `/usr/local/bin/yu`.
