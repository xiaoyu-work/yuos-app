# Diagnostics

`hardware-center` exposes nine MCP tools for the system summary, CPU, GPU,
PCI, USB, memory, storage, drivers and thermals, read with the standard
`lscpu`/`lspci`/`lsusb`/`lsblk` tools and `/proc`/`/sys`.

`crash-doctor` exposes recent crashes, diagnosis and backtrace tools backed by
the systemd journal and `coredumpctl`.

`netdiag` exposes interface, route, DNS, TCP and staged diagnosis tools using
`ip`, `resolvectl` and a direct TCP connect probe.

Each App keeps its own permission; product grouping does not combine them.

See [MODULE.md](MODULE.md) for source navigation and commands.