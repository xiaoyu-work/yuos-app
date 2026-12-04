# DeckCraft

PowerPoint (.pptx) editor for Yu OS, vendored from
[storytold/deckcraft](https://github.com/storytold/deckcraft) at `c405f4005f61c3f914d9abedd8eb870f5de6a92c`
(MIT OR Apache-2.0). Upstream icons, `NOTICE` and `ATTRIBUTION.md` are kept;
ArtCraft brand marks are removed as upstream requires for forks.

| Path | Responsibility |
| --- | --- |
| `apps/deckcraft/app.json` | Installed identity and desktop launch |
| `native/deckcraft/` | Complete upstream workspace; Yu OS adds the `justfile` installer and skips the Host `--gui` selector in `apps/deckcraft/src/main.rs` |
| `native/LICENSE` | Upstream MIT and Apache-2.0 texts |

Build: `python3 tools/native_build.py deckcraft build`.
