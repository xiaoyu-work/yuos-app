# Terminal Product

Own the complete native Terminal UI and the existing `exec` App implementation.
The OS owns process authority, sandbox enforcement, filesystem snapshots and
fixed native desktop activation. Interactive PTYs and the `exec` process
registry remain separate; this source move does not consolidate sessions.

| Path | Responsibility |
| --- | --- |
| `apps/exec/app.json` | Six CLI operations and matching MCP tools |
| `apps/exec/main.py` | Bounded capture, script invocation and background process registry |
| `apps/exec/server.py` | Existing manifest operation-to-MCP adapter |
| `apps/exec/test_main.py` | Scratch isolation, shell scope, execution and service regressions |
| `apps/yuos-term/` | Native descriptor and independent three-tool/grant contracts |
| `native/yuos-term/` | Full terminal renderer, PTYs, configuration, resources, packaging and tests |
| `native/yuos-term/src/cli.rs`, `native/yuos-term/test/unit/cli.rs` | Native option/command parsing and bounded GUI argv regressions |
| `native/yuos-term/src/product.rs` | Compiled-in shared command adapter, direct UI file writes and New Window (spawns itself) |
| `native/test_process.py` | Real authenticated stdio binary with isolated command and OS-service fixtures |
| `package.json` | Product-owned staging and test inputs |

The source move preserves identity, capability declarations, output shapes
and `YUOS_DATA_DIR/proc` state. Shared environment scrubbing and atomic writes
come from `yuos-sdk`. No App-to-App invocation is introduced.
Native MCP embeds the canonical `exec` command implementation as a private
library, not an App call; it uses only bounded run and PATH lookup, never the
background registry. The worker's authenticated broker session stays intact:
caller metadata never replaces it or manufactures snapshot authority. Command
children retain environment scrubbing and the native Host sandbox/grants.

UI state writes go directly to the user's files. MCP cannot use the human UI
write adapter. New Window and `term.open` spawn this Terminal executable (with
`--working-directory`), as upstream COSMIC Terminal does; `term.open` first
checks the existing `proc.spawn:yuos-term` grant.
Terminal AI runs inside the active PTY, triggered by `@` followed by a space
at the start of a command line. The standalone ATerm agent lives in
`native/yuos-term/agent/`, including its tool registry, scheduler, confirmations,
plan mode, skills, memory, context compression and streaming Markdown.
Its model adapter invokes this binary's private `--ai-chat` entry, which calls
`yuos_sdk::ai::chat_stream`; credentials, model selection, consent, budget and
audit remain OS-owned. The SDK's function-count limit is respected by one
typed `terminal_tool` dispatcher exposing the complete ATerm tool registry.
PTY startup, renderer fallback and password-manager integration remain intact.
The header/menu Agent App launch actions are removed; the old explain-output
shortcut is accepted in saved configurations but no longer bound to an action.
Every tab and split has its own conversation and prompt files. No credentials,
histories or user state are moved.
PTY shells start through `env -u` without the Terminal App identity
(`YUOS_APP_ID`, `YUOS_SESSION`, `YUOS_DATA_DIR`, ...), so `yu` typed by the
user runs as a direct user CLI session, as in macOS/Windows terminals.

The build requires Node.js 22+, npm and the native Rust/toolkit prerequisites.
Cargo builds the locked agent dependencies and embeds its standalone bundle in
the signed native binary. Normal launches require Node.js and ripgrep, not
Copilot CLI or an active system Agent. Temporary query/context files are removed
after reading; conversation state lasts for the terminal session. ATerm source
pin and license are recorded in [native provenance](native/PROVENANCE.md).

```bash
python3 tools/test.py terminal
python3 tools/stage.py terminal --root build/terminal-stage
python3 tools/native_build.py terminal test
python3 tools/native_build.py terminal build
python3 products/terminal/native/test_process.py
```

Run on Linux/WSL. Background-process tests use mock processes and temporary
registries; the direct execution regression runs a short-lived Python child.
Native process tests require bubblewrap and use synthetic broker/command
executables, never an interactive shell, GUI or live keyring. `just install`
in the generated native tree retains upstream desktop/icon/metainfo paths.

Native startup uses shared `yuos-app-gui-argv` with the published SDK's
GUI-launch signal, removing only one leading Host `--gui` after MCP dispatch.
The native parser still handles argv0, help/version early exits, working-directory
values, unknown-argument warnings and unmanaged daemonization as before.
Managed GUI launches stay in the foreground for the common Host's captured
lifetime; the GUI-mode signal grants no authority. `-e`, `--command`
and `--` stop option scanning; every suffix token stays in the command,
including `--gui` and option-like values. Working-directory OS bytes are
preserved; shell strings retain the existing terminal backend conversion.
The included Rust parser regressions use the `cli::tests::` filter.

The native payload now selects one real `bin/yuos-term` for primary GUI and
MCP, with original resources/licenses in the App snapshot. Its legacy command
routes through `yu app yuos-term --gui`, preserving argument boundaries and
Host errors. PTY, argument and resource acceptance remains separate; see
[native payloads](../../docs/native-payloads.md).
