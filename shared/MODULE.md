# Shared Build Resources

This directory holds only repository-level build/template assets that are copied
or linked into isolated product packages at build/staging time. Each App remains
isolated at runtime with no shared App process or runtime library.

| Source | Role |
| --- | --- |
| `rust/toolkit/` | Vendored `libcosmic`/`iced` GUI toolkit fork used at compile time by native Apps |
| `web/` | Static Web UI presentation helpers (`client.js`, `ui.js`, `ui.css`) copied into each product's own `web/shared/` during staging |

Product-specific dependencies live inside their owning product (for example,
`products/launcher/native/launcher-backend/`), and each native App handles its
own `--gui` argv stripping inline.

The GUI toolkit watches local configuration and state files when the session
bus does not provide a running or activatable COSMIC settings daemon.

