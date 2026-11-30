# Calendar Product

Own Calendar's local event operations, Google/Outlook integration, MCP
entrypoint, Web UI, manifest and tests. The system Agent coordinates cross-product
work; Calendar never calls another App.

| Path | Responsibility |
| --- | --- |
| `apps/calendar/app.json` | Existing identity, provider choices and per-provider authority |
| `apps/calendar/main.py` | Local SQLite events and remote provider operations |
| `apps/calendar/invite_ics.py` | Bounded parser for single-event imports |
| `apps/calendar/server.py` | MCP transport over the same implementation |
| `apps/calendar/test_main.py` | Local event and provider behavior |
| `web/` | Calendar Web UI for local, Google and Outlook calendars |
| `PROVENANCE.md` | Source origin and ownership |
| `package.json` | Product-owned installation and test inputs |

The source move preserves the installed `calendar` identity, data paths and
grants. The OS retains the SDK/runtime, worker isolation, data-partition
migration, policy and credential authority. App-owned support comes from
[`shared/python`](../../shared/python).

## Activity event objects

The `local-event`, `google-event` and `outlook-event` types fix the provider
in their declaration. Each resolver takes only `--id`, checks its existing
provider-specific grants and returns a canonical App reference. Local
resolution opens an existing database read-only and never creates a missing
store. Remote IDs are encoded as individual API path segments.
List/create/update results carry the same references without renaming the
App, copying account data or treating an object reference as permission.

## Provider invitations and responses

Successful mutations publish owner-bound `app:calendar` events through the
public SDK and exact named IPC grant. References remain reported data; an
event does not prove guest delivery or supply task authority. Publication
failures preserve the original result without repeating the calendar effect.

`invite` explicitly creates a Google/Outlook meeting with 1..100 distinct
attendee addresses and requests provider delivery. `respond` accepts,
tentatively accepts or declines as the authorized calendar owner. Both require
explicit confirmation before App policy checks; confirmation is not OS consent.
Google responses change only the `self` attendee and use the returned ETag
for conditional patching. Outlook uses its dedicated response actions.
Times require offsets; Outlook receives explicit UTC date/time values.
Local event CRUD is unchanged and does not pretend to deliver invitations.
Returned notification fields report requested delivery, not guest receipt.

## Importing an email invitation

The MCP-only `calendar.import_invite` tool reuses
`import_invite(ics, response=None, *, source, verified_organizer)` to apply an
Email-confirmed action to the current owner's local Calendar.
It requires the existing `data.db.write:Name(calendar)` permission and takes `ics` and `response`
(`accept`, `tentative`, or `decline` for `METHOD:REQUEST`; omitted for
`METHOD:CANCEL`). Success returns only `event_id` and `status` (`accepted`,
`tentative`, `declined`, or `cancelled`). A decline or cancellation retains the
receipt ID but leaves no event in the agenda. Calendar does not send RSVP.

Only a single non-recurring `VEVENT` in a UTF-8 iCalendar 2.0 `VCALENDAR` of up
to 64 KiB is accepted. Requests need a UID, organizer and attendee `mailto:`
addresses, a summary, and explicit UTC start and end times. Cancels need a UID,
organizer, and explicit sequence. The parser does not load attachments or URLs;
recurrences, nested components, all-day dates, and non-UTC times are unsupported.

The existing `calendar/events.db` stores import receipts and event changes in
one transaction. Within the owner's partition, each verified source mailbox,
organizer, and UID maps to one receipt ID. An identical revision returns that
ID without rewriting the event. A higher sequence can update it; lower or
conflicting revisions fail. Cancellation must match a previous import and
retains its revision so stale invitations cannot recreate it. Business errors
use `invalid_invitation`, `invite_not_applicable`, `stale_invitation`, or
`invitation_conflict`.

The tool declares `app_access.callers: ["email"]` and accepts the
`source_mailbox` and `organizer` assertions. Its handler requires both statements
and an authenticated `app` caller with ID `email`, so Agent/CLI callers cannot
import invitations. These are claims made by the signed Email App, not facts
verified by the OS. Email must confirm the user's action and establish the
source mailbox and organizer before calling. The handler compares the organizer
assertion against the iCalendar organizer; the arguments contain no authority
or caller bindings. Calendar does not add a CLI operation or a desktop entry
for this tool.

The shipped `yuos-core` App-call contract binds the caller to its signed package
and authorizes the target from its own needs, without inheriting Mail grants.
Built-in App calls do not show an additional OS prompt. Actual end-to-end use
requires the matching SDK/runtime, Mail's `app_calls` declaration and confirmed
invitation action, and signed packages with these manifests installed.

From the repository root:

```bash
python3 tools/test.py calendar
python3 tools/stage.py calendar --root build/calendar-stage
```
