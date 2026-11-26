# Clipboard Product

Own `clipboard-manager`'s status/types/read/write/clear MCP tools and its Web selection UI.

| Path | Responsibility |
| --- | --- |
| `apps/clipboard-manager/app.json` | Selection read/write grants, exact source read and clear confirmation |
| `apps/clipboard-manager/main.py` | Selection/MIME/source validation and typed `yu __clipboard` requests |
| `apps/clipboard-manager/server.py` | Direct SDK MCP handlers |
| `apps/clipboard-manager/test_main.py` | Direct/SDK routes, selection defaults, scopes, validation and broker errors |
| `web/` | Independent selection UI and reviewed clipboard actions |
| `PROVENANCE.md` | Source origin and ownership |
| `package.json` | Product-owned staging and test inputs |

The Web views use a compact selection workspace or a CopyQ list and preview,
depending on the owning App identity. They do not switch between identities;
window controls are supplied by the Host. Choosing an already loaded preview
makes no service request.

Preserve installed identity and separate `clipboard.read:selection` from
`clipboard.write:selection`. Write additionally needs `fs.read` for its exact
canonical source path. Clear requires exact true confirmation. The primary
selection is opt-in; omitted MIME stays omitted at the App boundary so the OS
can supply its existing default.

The OS owns user-session/Wayland validation, wl-clipboard execution, bounded
content transfer, source descriptors and write serialization. App code does
not read the compositor or execute wl-copy/wl-paste directly. Relocation copies
no clipboard contents, history or session state.

```bash
python3 tools/test.py clipboard
python3 tools/stage.py clipboard --root build/clipboard-stage
```

Tests use synthetic broker responses, never live clipboard content.
