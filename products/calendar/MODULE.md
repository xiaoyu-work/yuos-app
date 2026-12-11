# Calendar Product

Own Calendar's native GUI, local events and tasks, Google/Outlook/CalDAV
integration, CLI/MCP entrypoint, Web UI, manifest and packaging. The system
Agent coordinates cross-product work; Calendar never calls another App.

| Path | Responsibility |
| --- | --- |
| `apps/calendar/app.json` | Identity, operations, MCP tools and objects |
| `native/yuos-calendar/` | Native app (COSMIC Calendar + Tasks fork) |
| `native/yuos-calendar/src/service.rs` | Shared business logic for CLI, MCP and GUI writes |
| `native/yuos-calendar/src/mcp.rs` | MCP tools over the same service |
| `native/yuos-calendar/src/invite_ics.rs` | Bounded parser for single-event invitation imports |
| `native/yuos-calendar/src/app/tasks.rs` | Tasks views, sub-tasks, details and trash |
| `web/` | Calendar Web UI over the MCP tools |
| `PROVENANCE.md` | Source origin and ownership |
| `package.json` | Product-owned installation and native build inputs |

`yuos-calendar` dispatches by launch mode: `--gui` (or a desktop launch) opens
the window, `YUOS_MCP_SERVER=1` serves MCP over stdio, and otherwise the
declared operation runs once and prints its JSON result.

Data lives in the App data directory under `calendar/`: one JSON file per
calendar holds its events and tasks. No legacy SQLite data is migrated.

## Credentials

Provider sign-in belongs to the OS (`yu credential oauth-login google` or
`microsoft`). Calendar only reads `GOOGLE_ACCESS_TOKEN` and
`MICROSOFT_ACCESS_TOKEN`; the OS refreshes them. CalDAV passwords are stored in
Calendar's own credential namespace. A missing or rejected credential is an
explicit `auth_required` error.

## Tasks

Tasks are `VTODO` items in a local calendar, so ICS import/export round-trips
them with other clients. Views follow upstream Tasks: All, My Day, Favorites,
Completed and Trash. A task has notes, due date, priority, favorite, tags,
reminder and sub-tasks. Deleting moves a task and its sub-tasks to the trash;
permanent deletion requires a trashed task.

Operations: `lists`, `tasks`, `task`, `task_create`, `task_update`,
`task_complete`, `task_delete` and `task_restore`. The `task` object type
resolves `app://calendar/task?...` references. Every task change publishes an
`app:calendar` task activity event.

## Activity event objects

The `local-event`, `google-event` and `outlook-event` types fix the provider
in their declaration. Each resolver takes only `--id`, checks its existing
provider-specific grants and returns a canonical App reference. Local
resolution reads the existing store and never creates it. Remote IDs are encoded as individual API path segments.
List/create/update results carry the same references without renaming the
App, copying account data or treating an object reference as permission.

## Provider invitations and responses

Successful mutations publish owner-bound `app:calendar` events through the
public SDK and exact named IPC grant. References remain reported data; an
event does not prove guest delivery or supply task authority. Publication
failures preserve the original result without repeating the calendar effect.

The `today` desktop widget uses `calendar.widget_agenda`, a read-only MCP tool
that returns at most twelve local events as a bounded declarative snapshot. The
OS validates the snapshot and renders it; Calendar does not supply UI markup.
The `tasks` widget uses `calendar.widget_tasks` the same way for today's and
overdue open tasks. Agenda and task rows link to their corresponding local
event or task; the agenda opens the event editor, and task rows open task
details. The agenda has a New event action, and the tasks widget's New task
action focuses its task entry field.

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
the native `import_invite` handler to apply an
Email-confirmed action to the current owner's local Calendar.
It takes `ics` and `response`
(`accept`, `tentative`, or `decline` for `METHOD:REQUEST`; omitted for
`METHOD:CANCEL`). Success returns only `event_id` and `status` (`accepted`,
`tentative`, `declined`, or `cancelled`). A decline or cancellation retains the
receipt ID but leaves no event in the agenda. Calendar does not send RSVP.

Only a single non-recurring `VEVENT` in a UTF-8 iCalendar 2.0 `VCALENDAR` of up
to 64 KiB is accepted. Requests need a UID, organizer and attendee `mailto:`
addresses, a summary, and explicit UTC start and end times. Cancels need a UID,
organizer, and explicit sequence. The parser does not load attachments or URLs;
recurrences, nested components, all-day dates, and non-UTC times are unsupported.

`calendar/invite-imports.json` holds import receipts under a file lock. Within the owner's partition, each verified source mailbox,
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

Email does not call this tool through the generic App-call route. Its
`email.invite_respond` MCP tool uses the OS `calendar-invitations` broker
(`yuos_sdk.calendar.apply_invitation`): the first call returns
`approval_required` with an `approval_id`; after the owner chooses Allow Once
in the protected OS review, Email repeats the identical call with that ID, and
the OS invokes this signed handler with the two assertions. The approval is
single-use, expires five minutes after proposal, and is bound to the owner,
both signed packages, the ICS bytes, mailbox, organizer, and response.

From the repository root:

```bash
python3 tools/native_build.py calendar test
python3 tools/native_build.py calendar build --release \
  --target-dir build/native-package-target --app-root build/prepared/calendar
```
