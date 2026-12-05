# Yu OS Browser AI — WebExtension

The Helium extension provides an independent Browser AI side panel and
permission-gated controls for the user's logged-in tabs. Its AI conversation
is separate from the system Yu OS Agent.

## Layout

| File | Purpose |
|------|---------|
| `manifest.json` | MV3 manifest; the side panel is unavailable in private windows and uses Chromium tab groups. |
| `background.js` | Service worker. Owns the native messaging port to `com.yuos.browser`. Translates verbs into `chrome.tabs.*` / `chrome.scripting.*` and forwards to `content.js`. |
| `content.js`    | Per-frame DOM helper. Owns the per-page element ref table, executes `query` / `click` / `fill` / `snapshot`. |
| `popup.html` + `popup.js` | Chat and task side panel with streamed replies, page/tab-group/all-tab context, local conversation history, and Stop. |

Click the toolbar button to open the side panel alongside the current page.
The panel talks to the separate `com.yuos.browser_chat` host installed by
Yu OS Core. That host sends Browser AI requests to the configured model through
`yu ai chat`; it does not call the system Agent or its bridge. The panel stores
conversations and task history in the extension's local storage. Tasks execute
while the panel remains open; stopping or closing the panel interrupts an
active browser task. A restored side panel is closed on browser startup.

The panel can scope a conversation to one tab, a tab group, or all web tabs in
the current window. It sends selected page text to the AI gate; `@` references
attach additional tabs. Browser control actions still run through the
extension's origin-checked content helpers.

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
Browser APT upgrades update the extension and its launcher together; reload
the extension/browser normally after an update.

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
The separate chat registration is installed by `yuos-core`; its host accepts
only Browser AI assist requests and has no Agent-bridge route.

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
