# Released Web Apps

Product Web interfaces live under their owning source group's `web/`.
`package.json` explicitly declares `web_ui.source: "web"` and the consuming
App IDs. Capability-client interfaces remain capability clients, not new
products or installed identities.

Canonical staging includes the product interface, bundled App-owned
presentation helpers, and a package-local `web-ui.json` descriptor. These
files are part of the ordinary signed App inventory. A Web interface does
not introduce a manifest privilege flag, merge another App's grants, or
import an OS checkout. Native preparation uses the same UI assembly before
binding its complete source inventory.

The `yuos.web-app/v1` browser transport uses an isolated, script-enabled
sandbox without same-origin privilege. The OS Host supplies the owning
App's authenticated tool descriptions and a view-bound message nonce.
Messages may call only that App's declared MCP tools. The Host retains the
Web credential; App frames receive neither it nor another App's identity.
Every call uses the existing owner-scoped App service and ordinary capability,
review, cancellation and audit checks. Normal App operations require no model
request or running Agent task.

The script-only sandbox also forbids native form navigation. Bundled
presentation helpers cancel submit-button clicks and input Enter keys, check
HTML validity and the pending submitter, and dispatch the existing JavaScript
submit handler. Do not add `allow-forms` or same-origin access to make a form
work. A required confirmation remains unchecked until the user selects it.

Shared UI styles pair `--accent` with `--accent-ink` for primary actions and
provide `--field-line` and `--focus` for input boundaries and keyboard focus.
Custom palettes should keep these pairs legible in both themes. When adapting
a multi-pane UI to a narrow window, verify that each primary control can
actually be reached; a clipped viewport can hide an unusable layout.

The App Store obtains only authenticated release metadata and immutable
payloads from `xiaoyu-work/yuos-app`. Installation uses the OS's protected
human review and verified directory installer. Catalog signatures, package
signatures, digests and freshness checks are complementary; none grants
runtime permissions. A missing release, unsupported resource or dependency
is an explicit failure, never a source-checkout or unconfined fallback.

Source UI completion is not release approval. The existing publication gate,
independent versions, platform pin, installed identities and native resource
acceptance requirements remain unchanged.

Release publication additionally requires an owner-approved published `yu`
provenance tool URL/SHA256, its App publisher key ID, the public
`YUOS_APPS_PROVENANCE_PUBLISHER_JSON` repository variable in `yuos.trust/v1`
format, and the dedicated `YUOS_APPS_PROVENANCE_SIGNING_PRIVATE_KEY` secret
in `yuos.signing-key/v1` format. The public OS signer signs
the exact tested Debian App directories; the producer does not implement a
second signature algorithm. Its immutable snapshot assets and authenticated
Store index are published together with the existing App release transaction.
Neither workflow configuration nor this source feature authorizes a release
or changes the platform dependency pin.
