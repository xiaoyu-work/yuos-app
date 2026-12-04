# GridCraft

Excel (.xlsx) editor for Yu OS, vendored from
[storytold/gridcraft](https://github.com/storytold/gridcraft) at `623061303f437ed91124d44fb1a092b3aeeb18ac`
(MIT OR Apache-2.0). Upstream icons, `NOTICE` and `ATTRIBUTION.md` are kept;
ArtCraft brand marks are removed as upstream requires for forks.

| Path | Responsibility |
| --- | --- |
| `apps/gridcraft/app.json` | Installed identity and desktop launch |
| `native/gridcraft/` | Complete upstream workspace; Yu OS adds the `justfile` installer and skips the Host `--gui` selector in `apps/gridcraft/src/main.rs` |
| `native/LICENSE` | Upstream MIT and Apache-2.0 texts |

Build: `python3 tools/native_build.py gridcraft build`.
