# yuos-player
WIP COSMIC media player

## Yu OS MCP service

The App Host starts `/usr/bin/yuos-player` with `YUOS_MCP_SERVER=1`.
This mode checks the Yu OS App permission and then controls the running
player through its own MPRIS endpoint (`org.mpris.MediaPlayer2.com.yuos.Player.*`)
on the session bus; it never selects another player. The normal
GStreamer/libcosmic UI publishes live state and accepts the same playback
commands over that endpoint. See the [product guide](../../README.md) for permissions,
builds and limitations.

## Native GUI arguments

After MCP dispatch, SDK GUI mode removes only one exact argv[1] `--gui` Host
selector before the existing lexer. Media order, file canonicalization and
`--size`/`--thumbnail` values (including values beginning with `--`) are
unchanged. Unknown flags and invalid sizes still warn and continue; help/version
still exit successfully. The lexer does not gain a new `--` end-of-options
state. `test/unit/argparse.rs` tests this boundary without playback or a GUI.
Thumbnail and resource authority are unchanged.
