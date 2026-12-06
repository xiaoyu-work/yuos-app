# Yu OS Store

The complete native `yuos-store` fork lives in `native/yuos-store`,
including its original default renderer, Flatpak/PackageKit D-Bus UI,
translations, resources, nested `flathub-stats` helper and locked dependency
graph. Its four MCP tools retain independent native grants using the embedded
read-only APT catalog backend (`catalog_backend.py`). Human UI file handling
uses OS policy and snapshots; window activation uses the fixed OS Store target.
The standalone `pkg` wrapper App is retired.

The desktop **Yu Apps** tab shows signed releases from this repository.
**Linux Apps** browses the configured APT and signed Flatpak catalogs, and
**Updates** shows available releases separately. **Check for updates** refreshes
software indexes without installing anything. Installs and updates use the
protected OS review and retained status; Flatpak requires a configured signed
remote. The Agent Web Store is separate and does not list Linux software.

**Ask Yu** opens a chat pane inside the native Store. The Store's own agent
uses the Yu OS SDK and the user's configured chat model, with read-only
search of the Store's loaded Yu Apps and Linux Apps catalogs. It cannot
install, remove, or launch apps. Chat requires optional model permission
in **Settings → Applications** and a model that supports function calls;
browsing and installing apps do not require AI.

When the first Debian AppStream preview is no longer available at its URL,
the Store tries Debian Screenshots for that package. Unavailable images do
not leave empty slots in the gallery.

See [native/PROVENANCE.md](native/PROVENANCE.md) for source origins and licensing.

See [MODULE.md](MODULE.md) for source navigation and commands.
