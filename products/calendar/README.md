# Calendar

Local events and Google/Outlook calendar operations, with one business
implementation behind the existing CLI, MCP and Web UI surface.

Source has moved from Yu OS without changing the `calendar` manifest,
runtime behavior, provider selection or database layout. The OS still owns
capability enforcement, credential access and App data-partition migration.

See [MODULE.md](MODULE.md) for entrypoints and product commands. Development
uses the repository's immutable SDK/runtime and shared-library lock, never a
sibling OS checkout.
