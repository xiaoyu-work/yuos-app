# Cosmic Notifications

Layer Shell notifications daemon which integrates with COSMIC.

# Building

Cosmic Notifications is set up to build a deb and a Nix flake, but it can be built using just.

Some Build Dependencies:
```
  cargo,
  just,
  intltool,
  appstream-util,
  desktop-file-utils,
  libxkbcommon-dev,
  pkg-config,
  desktop-file-utils,
```

## Build Commands

For a typical install from source, use `just` followed with `sudo just install`.
```sh
just
sudo just install
```

If you are packaging, run `just vendor` outside of your build chroot, then use `just build-vendored` inside the build-chroot. Then you can specify a custom root directory and prefix.
```sh
# Outside build chroot
just clean-dist
just vendor

# Inside build chroot
just build-vendored
sudo just rootdir=debian/yuos-notifications prefix=/usr install
```

# Debugging & Profiling

## Profiling async tasks with tokio-console

To debug issues with asynchronous code, install [tokio-console](https://github.com/tokio-rs/console) and run it within a separate terminal. Then kill the **yuos-notifications** process a couple times in quick succession to prevent **cosmic-session** from spawning it again. Then you can start **yuos-notifications** with **tokio-console** support either by running `just tokio-console` from this repository to test code changes, or `env TOKIO_CONSOLE=1 yuos-notifications` to enable it with the installed version of **yuos-notifications**.

## Yu OS MCP service

The App Host starts `/usr/bin/yuos-notifications` with `YUOS_MCP_SERVER=1`.
This mode calls `org.freedesktop.Notifications` (Notify / CloseNotification)
on the user's session bus. The manifest owns the tool catalog.

`notify.post` returns the notification's numeric id as a string;
`notify.close` takes that id. `app_name` is only a display label. `expire_ms`
(-1/default, 0/forever, positive milliseconds) is the Notify timeout and
`transient` sets the freedesktop `transient` hint.

The GUI, like upstream COSMIC Notifications, owns `org.freedesktop.Notifications`
on the session bus; numeric IDs are bound to their D-Bus sender, and the panel
uses its private connection for user dismissal. Existing local desktop
DND/configuration remains an additional presentation mute. No legacy `notify` JSON history or settings are imported or removed.
