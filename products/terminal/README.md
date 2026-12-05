# Terminal

The `exec` App provides command execution, script invocation, executable
lookup and background process start/stop/list operations. It keeps the
existing CLI and MCP adapter, bounded output capture and process registry.

Process permissions and sandbox enforcement remain in Yu OS. This source
move does not rename the App or migrate user data. The native Terminal includes
ATerm's own agent: type `@ ` at the start of a shell command line to ask a
question or perform a task using the current directory and terminal output.
Replies, tool confirmations and questions appear in the same terminal.
Tabs and splits keep separate conversations. AI uses the configured Yu OS
model through the SDK, not Copilot CLI or the system Agent App.

See [MODULE.md](MODULE.md) for implementation boundaries and commands.
