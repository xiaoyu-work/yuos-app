# Yu OS Agent — WebExtension

The user-facing half of `browser-attached`. It lets the user talk to the
system Yu OS Agent in Helium and gives that Agent permission-gated tools for
the user's logged-in browser tabs.

## Layout

| File | Purpose |
|------|---------|
| `manifest.json` | MV3 manifest; the side panel is unavailable in private windows. |
| `background.js` | Service worker. Owns the native messaging port to `com.yuos.browser`. Translates verbs into `chrome.tabs.*` / `chrome.scripting.*` and forwards to `content.js`. |
| `content.js`    | Per-frame DOM helper. Owns the per-page element ref table, executes `query` / `click` / `fill` / `snapshot`. |
| `popup.html` + `popup.js` | Chat side panel with streamed replies and Stop. |

Click the toolbar button to open the side panel alongside the current page.
The panel talks to the separate `com.yuos.browser_chat` host installed by
Yu OS Desktop. It uses the existing system Agent and Job state; stopping
a reply cancels its Job. Closing the panel does not cancel the Job; reopening
it in the same window reconnects.

Each message shares the current tab's ID and site origin rather than
its full URL or contents. Read and write permissions still come from `yuosd`,
not from opening the panel.

DOM messages are sent only to frame `0`, and the content script exits if it is
ever injected into a child frame. Element refs therefore cannot collide across
iframes or authorize actions against a different embedded origin. A random
per-document ref nonce also makes refs fail closed after navigation.

Every tab-content request carries an `expected_origin` injected by `yuosd`
after exact capability authorization. It includes the scheme, host, and
effective port. `background.js` checks it against the selected tab and
`content.js` checks it again in the page immediately before the DOM action.
Screenshot capture also rejects activation or navigation changes during the
capture interval. Callers cannot supply `allow_secret` or `allow_eval`; the
daemon injects those flags only after spending the corresponding capability.

DOM read operations deliberately omit current values from editable controls.
Responses contain labels, refs, sensitivity classification, and a
`value_present` boolean, but never password, OTP, payment, hidden-token, or
ordinary typed input values.

## Loading

The `yuos-app-browser` package installs the extension at
`/usr/share/yuos/extensions/yuos-agent-browser`. `yuos-core` installs the
separate chat Native Messaging host and its registration at
`/usr/lib/yuos/browser-chat-native-host` and
`/etc/chromium/native-messaging-hosts/com.yuos.browser_chat.json`. The
registration authorizes the extension ID derived from this manifest's key.
Chat also requires the local desktop Agent bridge to be running. Browser APT
upgrades update the extension and its launcher together; reload the
extension/browser normally after an update.

Load the installed directory unpacked, or this source directory during development:

```
helium --no-default-browser-check
# helium://extensions → Developer mode → Load unpacked
# Installed package: /usr/share/yuos/extensions/yuos-agent-browser
```

Note the resulting extension ID and put it into
`/etc/chromium/native-messaging-hosts/com.yuos.browser.json`'s
`allowed_origins` array so Helium will start the native host. This is the
upstream-compatible Linux path the Helium binary resolves.
The separate chat registration is installed by `yuos-core`; the host relays
chat to the local Agent bridge and does not start that bridge itself.

## Wire protocol

Same JSON envelope on both NM stdio and the AF_UNIX socket:

```
request:  { id, verb, args }
response: { id, ok: true,  result }
response: { id, ok: false, error }
```

The socket lives at `$XDG_RUNTIME_DIR/yuos-browser.sock`, has mode `0600`, and
accepts only a root peer. Sandboxed Apps never receive the socket; they call the
typed `system.browser.control` provider through the private runtime bridge.

See [`yuos/docs/browser-attached-design.md`](https://github.com/xiaoyu-work/Yu-OS/blob/main/docs/browser-attached-design.md) for the full architecture diagram and
the capability matrix.
