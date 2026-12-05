# Native Terminal provenance

`cosmic-term/` preserves all 162 tracked files and executable modes from
`desktop/term` at OS revision
`e9aa9b87f92d6d55e8466bc946bded9eef3bfdda`.
Its upstream is [`pop-os/cosmic-term`](https://github.com/pop-os/cosmic-term)
at `0a7fd0c26bf2`; the package declares GPL-3.0-only.
The original license, copyright notices, translations, themes, screenshots,
icons, Debian/Nix/build inputs, password integration and unit tests remain.

The original native Cargo.lock, upstream libcosmic/file-chooser libraries,
alacritty terminal and cosmic-text renderer graph are retained. This does not
substitute the OS's applet toolkit patches or remove the default renderer.
SDK bindings come from the checked-in `yuos-sdk/rust`.
Native MCP compiles the existing Terminal command implementation into the
binary through a private library adapter. No OS provider, capability authority,
snapshot implementation or user state is copied into this product.

`yuos-term/agent/` imports the standalone CLI, agent loop, scheduler, tools,
prompt/context helpers, MCP client and Markdown renderer from
[`xiaoyu-work/ATerm`](https://github.com/xiaoyu-work/ATerm) at
`df43f1745e849237788134ea081408ee90130789`, under `aterm/aterm-ai/src/`.
Its original MIT license is retained in `agent/LICENSE`. Angular/Electron,
provider transports, OAuth and Copilot SDK code are not imported.
The CLI model service is replaced with the Yu OS SDK bridge, Angular-only
types become standalone interfaces, Terminal-owned state uses `.yuos-term`,
and native shell integration supplies isolated per-PTY context/session paths.
The original agent loop, scheduling, approval and tool behavior are retained.
