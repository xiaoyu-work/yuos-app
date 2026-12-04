# WordCraft

Word (.docx) editor for Yu OS, vendored from
[storytold/wordcraft](https://github.com/storytold/wordcraft) at `0600244e11d454020ce0e836a6922d190ab8d492`
(MIT OR Apache-2.0). Upstream icons, `NOTICE` and `ATTRIBUTION.md` are kept;
ArtCraft brand marks are removed as upstream requires for forks.

| Path | Responsibility |
| --- | --- |
| `apps/wordcraft/app.json` | Installed identity and desktop launch |
| `native/wordcraft/` | Complete upstream workspace; Yu OS adds the `justfile` installer and skips the Host `--gui` selector in `apps/wordcraft/src/main.rs` |
| `native/LICENSE` | Upstream MIT and Apache-2.0 texts |

Build: `python3 tools/native_build.py wordcraft build`.
