# Yu OS Apps

Official application products for [Yu OS](https://github.com/xiaoyu-work/Yu-OS),
developed separately from the operating system.

Each product owns its UI, business implementation, Agent MCP surface,
manifests, resources, tests and build inputs. System services and authority
remain in Yu OS.

Shared capability clients are explicitly separate from business products:
[`capabilities/document-engine`](capabilities/document-engine/MODULE.md) owns
the legacy `doc` source and consumes Files' declared parsing library.
[`capabilities/storage-sdk`](capabilities/storage-sdk/MODULE.md) owns
`db` and `kv`, preserving their independent SQLite/JSON contracts and data
partitions. KV is not Agent memory.
[`capabilities/http`](capabilities/http/MODULE.md) owns the `net` HTTP client;
SDK/runtime, network authority and the shared transport remain OS-owned.
[`capabilities/ai-helpers`](capabilities/ai-helpers/MODULE.md) owns `summarize`,
an explicit-text AI client, not a provider or another product's AI gateway.
The independent App release selects **63 App identities**: **26 business product
groups plus four shared-capability groups (49 Agent, 14 desktop)**. Eleven
messaging connectors, the legacy `gateway-email` App, Widget Rail and `pkg` were
retired. Retained identities, consent and user namespaces are not merged;
source ownership is not backend consolidation or visual acceptance.

| Product | Source | Migration state |
| --- | --- | --- |
| Mail | [products/mail](products/mail/README.md) | Standalone headless SQLite + IMAP/SMTP/Himalaya Mail engine (`email`), Mail AI, three-pane Web UI and desktop launcher; Thunderbird dependency and legacy SMTP gateway retired |
| Calendar | [products/calendar](products/calendar/README.md) | Event operations, provider integration and complete native panel UI/build have moved; OS policy and data paths remain unchanged |
| Files | [products/files](products/files/README.md) | Complete native UI/library/companion, filesystem and Recoll MCP, shared document parsing and SDK AI; source moved, identities/data remain separate |
| Browser | [products/browser](products/browser/README.md) | `search`, `web`, `browser-attached`, Native Host and MV3 extension have moved; native browser UI remains pending |
| Terminal | [products/terminal](products/terminal/README.md) | Complete native UI/MCP/resources and `exec` operations have moved; interactive PTYs and the background-process registry remain separate, with shared-session integration pending |
| Containers | [products/containers](products/containers/README.md) | `container-manager` CLI/MCP source has moved; backend execution and authority remain OS-owned |
| Backup and Recovery | [products/backup-recovery](products/backup-recovery/README.md) | `backup-center` and `system-snapshot` have moved with separate permissions; execution, credentials and snapshot state remain OS-owned |
| Store | [products/store](products/store/README.md) | Complete native Store UI/MCP/resources and shared pkg catalog source; OS transactions and native grants stay separate; UI/backend data consolidation remains pending |
| Diagnostics | [products/diagnostics](products/diagnostics/README.md) | `hardware-center`, `crash-doctor` and `netdiag` have moved with separate permissions; privileged collection and network probes stay OS-owned |
| Storage | [products/storage](products/storage/README.md) | `storage-manager` has moved; UDisks2 execution and block-device checks stay OS-owned; existing data is unchanged |
| Settings | [products/settings](products/settings/README.md) | Complete native UI/workspace/MCP/resources plus eleven management Apps; twelve identities and provider grants remain independent; visual acceptance and backend consolidation remain separate |
| Security | [products/security](products/security/README.md) | `security-center`, `firewall-manager` and `usb-guard` have moved with separate grants; inspection, nftables/USB execution and durable state remain OS-owned |
| Maintenance | [products/maintenance](products/maintenance/README.md) | `config-editor` and `systemd` have moved with separate exact-path/unit grants; configuration/service execution, state and rollback remain OS-owned |
| Events and Audit | [products/events-audit](products/events-audit/README.md) | `event-center` and legacy `log` have moved; OS event/audit authority stays separate; typed audit-service integration remains pending |
| Launcher | [products/launcher](products/launcher/README.md) | Python/native MCP and complete native UI/build have moved and share product logic without App calls; OS shell catalog/history integration remains pending |
| Clipboard | [products/clipboard](products/clipboard/README.md) | Selection client and complete native CopyQ history panel have moved; Wayland authority stays OS-owned, and selection/history backend integration remains pending |
| Notification Delivery | [products/notification-delivery](products/notification-delivery/README.md) | One-shot `gateway-ntfy`, `gateway-pushover` and `gateway-webhook` have moved; durable notification service and Rust ntfy dispatcher stay OS-owned; service integration remains separate |
| Home Integration | [products/home-integration](products/home-integration/README.md) | `gateway-homeassistant` REST adapter has moved; external server/device state, OS egress and credentials remain separate; no new UI |
| Editor | [products/editor](products/editor/README.md) | Complete native UI, MCP, AI presentation, resources and build; filesystem/snapshot authority and AI providers remain OS-owned |
| Capture | [products/capture](products/capture/README.md) | Complete native portal client, MCP, translations/resources and original build; interactive UI stays in the OS portal, and non-interactive capture uses scoped OS authority |
| Media Player | [products/media-player](products/media-player/README.md) | Complete native video/audio UI, MPRIS/MCP, resources and original build; UI/MCP share live playback under separate owner-bound OS grants |
| Notifications | [products/notifications](products/notifications/README.md) | Complete native Layer Shell UI/crates/build and Python `notify` send/list; shared authoritative OS state/delivery with distinct producer grants; old JSON preserved in place, not imported |
| WordCraft | [products/wordcraft](products/wordcraft/README.md) | Vendored native Word (.docx) editor and CLI; desktop launch only, System Agent MCP pending |
| GridCraft | [products/gridcraft](products/gridcraft/README.md) | Vendored native Excel (.xlsx) spreadsheet and CLI; desktop launch only, System Agent MCP pending |
| DeckCraft | [products/deckcraft](products/deckcraft/README.md) | Vendored native PowerPoint (.pptx) presentation app and CLI; desktop launch only, System Agent MCP pending |

Start with [ARCHITECTURE.md](ARCHITECTURE.md) and [AGENTS.md](AGENTS.md).
The Desktop Shell is an OS component owned and built by `xiaoyu-work/Yu-OS`,
not an App in this repository.
Messaging connector sources are grouped under
[products/messaging-channels](products/messaging-channels/README.md), starting
with Discord, Telegram, Slack and WhatsApp.
Source relocation does not complete
authenticated inbound admission.

On Linux/WSL, run Mail contracts with `python3 tools/test.py mail`.
Run Calendar contracts with `python3 tools/test.py calendar`, or select both
products in one invocation: `python3 tools/test.py mail calendar`.
Run Doc and its shared Files consumers together with
`python3 tools/test.py files --capability document-engine`; stage only Doc with
`python3 tools/stage.py document-engine --kind capability --root build/doc-stage`.
Run DB and KV contracts with `python3 tools/test.py --capability storage-sdk`;
stage only DB with `python3 tools/stage.py storage-sdk --kind capability --apps db --root build/db-stage`,
or only KV with `python3 tools/stage.py storage-sdk --kind capability --apps kv --root build/kv-stage`.
Run HTTP contracts with `python3 tools/test.py --capability http`; stage its
client with `python3 tools/stage.py http --kind capability --root build/http-stage`.
Run Summarize contracts without live models with
`python3 tools/test.py --capability ai-helpers`; stage its client with
`python3 tools/stage.py ai-helpers --kind capability --root build/ai-helpers-stage`.
Native Mail uses `python3 products/mail/build.py build -j 8` after the
preparation described in its README.
Third-party Store `.deb` submissions are staged in
[`submissions/incoming/`](submissions/README.md) for mandatory owner review and
signing via `python3 tools/store_submission.py review` and `approve`.

## Craft Office sources

- [WordCraft](products/wordcraft/native/wordcraft) is based on [WordCraft by the ArtCraft Team](https://github.com/storytold/wordcraft) at [`0600244e11d4`](https://github.com/storytold/wordcraft/tree/0600244e11d454020ce0e836a6922d190ab8d492). Copyright (c) 2026 ArtCraft Team and the WordCraft contributors; licensed under [MIT](products/wordcraft/native/wordcraft/LICENSE-MIT) or [Apache-2.0](products/wordcraft/native/wordcraft/LICENSE-APACHE), at your option. The original app icon, [notices](products/wordcraft/native/wordcraft/NOTICE) and [asset attributions](products/wordcraft/native/wordcraft/ATTRIBUTION.md) are preserved.
- [GridCraft](products/gridcraft/native/gridcraft) is based on [GridCraft by the ArtCraft Team](https://github.com/storytold/gridcraft) at [`623061303f43`](https://github.com/storytold/gridcraft/tree/623061303f437ed91124d44fb1a092b3aeeb18ac). Copyright (c) 2026 ArtCraft Team and the GridCraft contributors; licensed under [MIT](products/gridcraft/native/gridcraft/LICENSE-MIT) or [Apache-2.0](products/gridcraft/native/gridcraft/LICENSE-APACHE), at your option. The original app icon, [notices](products/gridcraft/native/gridcraft/NOTICE) and [asset attributions](products/gridcraft/native/gridcraft/ATTRIBUTION.md) are preserved.
- [DeckCraft](products/deckcraft/native/deckcraft) is based on [DeckCraft by the ArtCraft Team](https://github.com/storytold/deckcraft) at [`c405f4005f61`](https://github.com/storytold/deckcraft/tree/c405f4005f61c3f914d9abedd8eb870f5de6a92c). Copyright (c) 2026 ArtCraft Team and the DeckCraft contributors; licensed under [MIT](products/deckcraft/native/deckcraft/LICENSE-MIT) or [Apache-2.0](products/deckcraft/native/deckcraft/LICENSE-APACHE), at your option. The original app icon, [notices](products/deckcraft/native/deckcraft/NOTICE) and [asset attributions](products/deckcraft/native/deckcraft/ATTRIBUTION.md) are preserved.

ArtCraft's separately licensed logos and marks are excluded; these forks are not
official ArtCraft releases. Upstream development logs are not included.

The root license covers first-party code imported from Yu OS; vendored
products retain their own licenses and notices.
