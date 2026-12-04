# Browser Product

Own the Browser product's search, headless and attached App implementations,
MCP contracts, Helium-compatible extension and Native Messaging launchers
against the installed upstream `helium-bin` runtime.

| Path | Responsibility |
| --- | --- |
| `apps/search/app.json` | Two search tools with explicit provider and exact host/credential scopes |
| `apps/search/main.py` | Google/Brave web and image requests, bounded responses and App memory records |
| `apps/search/server.py` | Direct SDK MCP handlers |
| `apps/search/test_main.py` | Validation, provider isolation, result parsing and failure regressions |
| `apps/web/app.json` | Existing five-operation CLI and matching MCP schemas |
| `apps/web/main.py`, `apps/web/server.py` | Headless reads, scraping, screenshots, forms and gated AI summaries |
| `apps/web/test_main.py` | URL canonicalization, MCP dispatch and existing engine/AI behavior |
| `apps/browser-attached/` | Attached-browser MCP tools and the canonical Native Messaging host |
| `extension/` | MV3 service worker, top-frame DOM helpers and native browser chat side panel |
| `native/helium/` | Pinned Helium source and Linux build scripts for browser-native UI work |
| `native/yuos/` | [Yu Browser downstream patch and build](native/yuos/README.md) for the native AI toolbar and side panel |
| `packaging/yuos-browser-host` | Unprivileged executable launching `apps/browser-attached/native_host.py` |
| `package.json` | Product-owned staging and test inputs |

Use `yuos-sdk` for SDK/runtime and credential-client helpers, and standard
library `urllib.request` for HTTP. The OS retains secret storage, memory, network authority and
the renderer process. No App invokes another App; searches never silently switch
provider or borrow an attached browser's login state.

```bash
python3 tools/test.py browser
python3 tools/stage.py browser --root build/browser-stage
```

Product unit tests use synthetic provider responses without live API keys.
OS integration tests exercise the published source through the real worker
sandbox and broker.

The `web` App uses the existing runtime bridge to send a typed render request
to `yuosd`. No browser socket, display, profile or direct network access
enters the App worker. A missing renderer fails explicitly. Screenshots
create a new PNG at an approved output path; form submissions keep the
separately approved HTTP path.

`package.json` binds both `installed_assets` to `browser-attached`. The same
staging contract used by the independent `yuos-app-browser` Debian package
installs the complete extension at `/usr/share/yuos/extensions/yuos-agent-browser`
and the executable `/usr/lib/yuos/yuos-browser-host`. That launcher executes the
canonical `/usr/lib/yuos/apps/browser-attached/native_host.py` with isolated system Python.
`yuos-core` supplies the OS browser
bridge directly without a separate virtual package; package dependencies never
confer an installed App identity or grant.
No duplicate transport is installed under `/usr/lib/yuos/browser-agent`.
Canonical `stage.py` invokes the asset helper once;
release assembly does not repeat it. Selecting only Search or Web does not add these
attached-browser assets.

Updating Browser updates its extension and launchers together. The App package
depends on the signed upstream Helium runtime and the matching OS renderer. The OS
`tools/install-browser-agent.sh` only validates installed files and configures
the chosen extension ID, Native Messaging registration and policy. It does not
clone App sources, copy package assets or alter browser profiles. Ordinary
extension/browser reload remains explicit; package upgrades do not kill user
processes or force-install an extension. See
[release ownership and validation](../../docs/releases.md).
The pinned Helium source and Linux build entrypoint are documented in
[`native/helium/README.md`](native/helium/README.md); they are source-only and do
not change the installed browser package.
`yuosd` owns capabilities, origin injection and privileged socket access.
Its OS transport retains owner-only runtime/socket validation, kernel Root-peer
admission, bounded Native Messaging frames and response correlation. It is
system transport, not another App entrypoint or an exemption from App hosting.
Every attached-browser tool still uses its ordinary authenticated App Host and
own exact grants. Live installed browser/extension acceptance remains separate
from source, unit and package checks.

The side panel uses a separate OS-owned Native Messaging host in the Desktop
package for the existing Yu OS Agent. Its tab context contains only the
tab ID and origin; the panel does not read page bodies, cookies, or model
credentials. Browser package upgrades do not require Desktop for MCP or CLI.

The optional decision path uses an active-tab `links` snapshot and follows one
fresh same-origin link reference after the ordinary App and OS checks. The App
does not invoke inference; the system Agent may rank the returned labels with
its configured owner-local decision model.
