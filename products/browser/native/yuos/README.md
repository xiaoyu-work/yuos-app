# Yu Browser

The Yu OS downstream patch changes Helium's native Chromium Views toolbar and
side panel. Regular browser windows get a **Yu AI** button beside the address
bar when the Yu OS Browser extension is enabled. It toggles the extension's
existing panel without requiring the user to pin the extension. The panel
starts at 400 px of content width and remains resizable.

The existing extension still renders Chat and Tasks and uses the installed
Yu OS Native Messaging registration. The patch grants no new permissions and
does not enable the assistant in incognito, guest, or app windows.

Build from the `yuos-app` root on Linux with Docker Buildx and `rsync`:

```bash
bash products/browser/native/yuos/build.sh
```

The wrapper stages the unmodified Helium pin and adds the Yu OS patch last
in the Linux patch series under `build/yu-browser/`. The resulting executable
is `build/yu-browser/build/src/out/Default/helium`. If the pin or downstream
patch changes, move the staged `build/src` aside; the wrapper can reuse its
download cache. This is a downstream development build and does not replace
the system's installed `helium-bin` package.

The patch is licensed under GPL-3.0 with Helium. Upstream files retain their
original license terms.
