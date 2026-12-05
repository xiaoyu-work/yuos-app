# Calendar provenance

The `calendar` identity, CLI/MCP contracts, invitation semantics and Web UI
originated in Yu OS. The native app in `native/yuos-calendar/` merges two
GPL-3.0-only upstreams:

- [`cosmic-ext-calendar`](https://github.com/cosmic-ext-orbit/cosmic-ext-calendar)
  at commit `d21bc19800031aff63120b58060d7d512978d4f2` (application base,
  calendar views, storage, sync, ICS import/export).
- [`cosmic-ext-tasks`](https://github.com/cosmic-ext-orbit/cosmic-ext-tasks)
  at commit `8008c64dab18b6021df57b598eabe31e0309b506` (task views, details,
  sub-tasks, priorities, reminders and trash, ported onto Calendar `VTODO`
  storage; no second store or app).

The upstream license is retained as `LICENSE` beside the native source and
under `native/`. COSMIC Accounts OAuth and keyring integration is replaced by
Yu OS credentials. The Python implementation was removed; no legacy SQLite
data is migrated.
