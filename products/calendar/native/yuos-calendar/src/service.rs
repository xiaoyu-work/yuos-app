// SPDX-License-Identifier: GPL-3.0-only

//! Calendar and task operations shared by the command line, MCP and desktop.

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, Write};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, UtcOffset};
use uuid::Uuid;

use crate::features::accounts::{self, Provider};
use crate::features::calendar_management::model::{CalendarKey, LocalCalendarMeta, Source};
use crate::features::event::model::{Event, EventKind, EventTime, Reminder, TaskDetails, TaskPriority};
use crate::invite_ics::{normalize_mailbox, parse_invitation};
use crate::shared::ids::{CalendarId, EventId};
use crate::shared::storage::LocalStorage;

pub type Options = BTreeMap<String, String>;

pub const OPERATIONS: [&str; 18] = [
    "invite",
    "respond",
    "local_event",
    "google_event",
    "outlook_event",
    "list",
    "create",
    "update",
    "delete",
    "today",
    "lists",
    "tasks",
    "task",
    "task_create",
    "task_update",
    "task_complete",
    "task_delete",
    "task_restore",
];

const BOOL_FLAGS: [&str; 6] = ["confirm", "favorite", "today", "completed", "permanent", "clear_due"];
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const GOOGLE_EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const OUTLOOK_EVENTS: &str = "https://graph.microsoft.com/v1.0/me/events";

/// Parse `--key value`, `--key=value` and boolean flags.
pub fn parse_argv(args: &[String]) -> Options {
    let mut options = Options::new();
    let mut index = 0;
    while index < args.len() {
        let token = &args[index];
        index += 1;
        let Some(flag) = token.strip_prefix("--") else {
            continue;
        };
        let (name, inline) = match flag.split_once('=') {
            Some((name, value)) => (name.replace('-', "_"), Some(value.to_owned())),
            None => (flag.replace('-', "_"), None),
        };
        let value = if BOOL_FLAGS.contains(&name.as_str()) {
            match inline {
                Some(value) => match value.trim().to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => "true".into(),
                    "0" | "false" | "no" | "off" => "false".into(),
                    _ => value,
                },
                None => "true".into(),
            }
        } else if let Some(value) = inline {
            value
        } else if index < args.len() {
            index += 1;
            args[index - 1].clone()
        } else {
            continue;
        };
        options.insert(name, value);
    }
    options
}

/// Convert MCP JSON arguments to the same options the command line produces.
pub fn options_from_json(input: &Value) -> Result<Options, String> {
    let Some(object) = input.as_object() else {
        return Err("arguments must be an object".into());
    };
    let mut options = Options::new();
    for (name, value) in object {
        let text = match value {
            Value::Null => continue,
            Value::String(text) => text.clone(),
            Value::Bool(value) => value.to_string(),
            Value::Number(value) => value.to_string(),
            Value::Array(_) | Value::Object(_) => value.to_string(),
        };
        options.insert(name.clone(), text);
    }
    Ok(options)
}

/// Run one operation and report its effect as App activity.
pub fn run(command: &str, options: Options) -> Value {
    let result = match command {
        "invite" => invite(&options),
        "respond" => respond(&options),
        "local_event" => local_event(&options),
        "google_event" => remote_event(Remote::Google, &options),
        "outlook_event" => remote_event(Remote::Outlook, &options),
        "list" => list(&options),
        "create" => create(&options),
        "update" => update(&options),
        "delete" => delete(&options),
        "today" => {
            let start = OffsetDateTime::now_utc().date().midnight().assume_utc();
            let mut options = options;
            options.insert("from".into(), format_instant(start));
            options.insert("to".into(), format_instant(start + Duration::days(1)));
            list(&options)
        }
        "lists" => lists(),
        "tasks" => tasks(&options),
        "task" => task(&options),
        "task_create" => task_create(&options),
        "task_update" => task_update(&options),
        "task_complete" => task_complete(&options),
        "task_delete" => task_delete(&options),
        "task_restore" => task_restore(&options),
        _ => return json!({"error": format!("unknown command: {command}")}),
    };
    let mut result = match result {
        Ok(Change::Read(value)) => return value,
        Ok(Change::Write(value, activity)) => (value, activity),
        Err(value) => return value,
    };
    if let Some(activity) = result.1 {
        if let Err(error) = activity.publish() {
            result.0["event_error"] = json!(error);
            result.0["effects_not_repeated"] = json!(true);
        }
    }
    result.0
}

enum Change {
    Read(Value),
    Write(Value, Option<Activity>),
}

type Outcome = Result<Change, Value>;

fn error(message: impl Into<String>) -> Value {
    json!({"error": message.into()})
}

/// One App event; the key changes whenever the reported data changes.
pub struct Activity {
    kind: String,
    entity: String,
    object: String,
    seed: Value,
    cron: Option<String>,
}

impl Activity {
    pub fn publish(&self) -> Result<(), String> {
        let key = json!({"kind": self.kind, "object": self.object, "seed": self.seed});
        let key = format!("calendar-{}", hex::encode(Sha256::digest(key.to_string())));
        yuos_sdk::events::publish(
            &format!("calendar.{}", self.kind),
            &key,
            Some(match &self.cron {
                Some(cron) => json!({"object": self.object, "cron": cron}),
                None => json!({"object": self.object}),
            }),
            Some(&self.entity),
        )
        .map(drop)
        .map_err(|error| error.to_string())
    }
}

/// Report a task change made in the desktop window.
pub fn task_activity(kind: &str, event: &Event) -> Activity {
    Activity {
        kind: format!("task.{kind}"),
        entity: event.id.0.to_string(),
        object: reference("task", &event.id.0.to_string()),
        seed: json!({"sequence": event.sequence, "updated_at": format_instant(event.updated_at)}),
        cron: cron_link(event),
    }
}

/// Report an event or task change made in the desktop window.
pub fn desktop_activity(kind: &str, event: &Event) -> Activity {
    if matches!(event.kind, EventKind::Task(_)) {
        return task_activity(kind, event);
    }
    let id = event.id.0.to_string();
    Activity {
        kind: format!("event.{kind}"),
        object: reference("local-event", &id),
        entity: id,
        seed: json!({"sequence": event.sequence, "updated_at": format_instant(event.updated_at)}),
        cron: cron_link(event),
    }
}

/// The Agent automation an entry mirrors, marked `yu-cron:<id>` in its description.
fn cron_link(event: &Event) -> Option<String> {
    let rest = event.description.as_deref()?.split("yu-cron:").nth(1)?;
    let id: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    (!id.is_empty()).then_some(id)
}

pub fn publish_desktop(kind: &str, event: &Event) {
    if let Err(error) = desktop_activity(kind, event).publish() {
        tracing::warn!("could not publish calendar activity: {error}");
    }
}

fn reference(object_type: &str, id: &str) -> String {
    yuos_sdk::objects::format_reference(&yuos_sdk::generated::ObjectRef {
        app_id: "calendar".into(),
        object_type: object_type.into(),
        object_id: id.into(),
        revision: None,
    })
    .unwrap_or_default()
}

fn with_object(provider: &str, mut event: Value) -> Value {
    if let Some(id) = event["id"].as_str().filter(|id| !id.is_empty()) {
        event["object"] = json!(reference(&format!("{provider}-event"), id));
    }
    event
}

fn event_activity(command: &str, provider: &str, result: &Value) -> Option<Activity> {
    let kind = match command {
        "create" => "event.created",
        "update" => "event.updated",
        "delete" => "event.deleted",
        "invite" => "event.invited",
        "respond" => "event.responded",
        _ => return None,
    };
    let event = result.get("event").cloned().unwrap_or(json!({}));
    let id = event["id"].as_str().or(result["id"].as_str())?.to_owned();
    let object = reference(&format!("{provider}-event"), &id);
    Some(Activity {
        kind: kind.into(),
        entity: id,
        object,
        seed: json!({"operation": command, "event": event, "response": result.get("response")}),
        cron: None,
    })
}

fn provider(options: &Options) -> Result<&str, Value> {
    match options.get("provider").map(String::as_str).filter(|p| !p.is_empty()) {
        None => Ok("local"),
        Some(provider @ ("local" | "google" | "outlook")) => Ok(provider),
        Some(_) => Err(error("invalid provider; expected local, google, or outlook")),
    }
}

// ---------------------------------------------------------------------------
// Time values
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum When {
    Date(Date),
    At(OffsetDateTime),
}

fn parse_when(value: &str) -> Result<When, Value> {
    let invalid = || error(format!("invalid datetime: {value}"));
    let text = value.trim();
    if text.len() == 10 {
        return Date::parse(text, format_description!("[year]-[month]-[day]"))
            .map(When::Date)
            .map_err(|_| invalid());
    }
    let mut text = text.replacen(' ', "T", 1);
    if let Some(t) = text.find('T') {
        if text.as_bytes().get(t + 6).is_none_or(|byte| *byte != b':') && text.len() >= t + 6 {
            text.insert_str(t + 6, ":00");
        }
    }
    if let Ok(at) = OffsetDateTime::parse(&text, &Rfc3339) {
        return Ok(When::At(at));
    }
    if let Some(dot) = text.find('.') {
        let digits = text[dot + 1..].bytes().take_while(u8::is_ascii_digit).count();
        text.replace_range(dot..dot + 1 + digits, "");
    }
    PrimitiveDateTime::parse(
        &text,
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]"),
    )
    .map(|at| When::At(at.assume_utc()))
    .map_err(|_| invalid())
}

fn parse_instant(value: &str) -> Result<OffsetDateTime, Value> {
    match parse_when(value)? {
        When::At(at) => Ok(at),
        When::Date(date) => Ok(date.midnight().assume_utc()),
    }
}

fn format_instant(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

fn format_date(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month() as u8, date.day())
}

fn event_time(start: When, end: Option<When>) -> Result<EventTime, Value> {
    let invalid = || error("invalid event times: end must follow start");
    match (start, end) {
        (When::Date(start), None) => Ok(EventTime::AllDay {
            start,
            end: start.next_day().ok_or_else(invalid)?,
        }),
        (When::Date(start), Some(When::Date(end))) if end >= start => Ok(EventTime::AllDay {
            start,
            end: if end == start { start.next_day().ok_or_else(invalid)? } else { end },
        }),
        (When::At(start), None) => Ok(EventTime::Timed {
            start,
            end: start + Duration::hours(1),
        }),
        (When::At(start), Some(When::At(end))) if end > start => Ok(EventTime::Timed { start, end }),
        _ => Err(invalid()),
    }
}

// ---------------------------------------------------------------------------
// Local storage
// ---------------------------------------------------------------------------

fn storage() -> Result<LocalStorage, Value> {
    let storage = LocalStorage::load().map_err(|err| error(err.to_string()))?;
    match storage.load_error() {
        Some(err) => Err(error(err.to_owned())),
        None => Ok(storage),
    }
}

fn write_error(err: crate::Error) -> Value {
    error(err.to_string())
}

fn default_calendar(storage: &mut LocalStorage) -> Result<CalendarId, Value> {
    let mut calendars: Vec<_> = storage
        .list_calendars()
        .into_iter()
        .filter(|calendar| !calendar.archived)
        .collect();
    calendars.sort_by_key(|calendar| (!calendar.visible, calendar.name.to_lowercase()));
    if let Some(calendar) = calendars.first() {
        return Ok(calendar.id);
    }
    let id = CalendarId::new();
    storage
        .create_calendar(LocalCalendarMeta {
            id,
            name: crate::fl!("personal-calendar"),
            description: None,
            color: None,
            visible: true,
            archived: false,
        })
        .map_err(write_error)?;
    Ok(id)
}

fn new_event(calendar: CalendarId, kind: EventKind, summary: String, time: EventTime) -> Event {
    let now = OffsetDateTime::now_utc();
    Event {
        id: EventId::new(),
        calendar: CalendarKey::Local(calendar),
        kind,
        summary,
        description: None,
        location: None,
        time,
        timezone: None,
        floating: false,
        color: None,
        rrule: None,
        repeat_before: None,
        predecessor: None,
        split_before: None,
        exdates: Vec::new(),
        rdates: Vec::new(),
        recurrence_id: None,
        series_id: None,
        ics_uid: None,
        attendees: Vec::new(),
        reminders: Vec::new(),
        source: Source::Local,
        external: None,
        created_at: now,
        updated_at: now,
        sequence: 0,
    }
}

fn touch(event: &mut Event) {
    event.updated_at = OffsetDateTime::now_utc();
    event.sequence = event.sequence.saturating_add(1);
}

fn non_empty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

/// Local ids are UUIDs; imported invitations keep their `evt-invite-` form.
fn local_id(id: &str) -> Option<EventId> {
    let raw = id.strip_prefix("evt-invite-").unwrap_or(id);
    Uuid::parse_str(raw).ok().map(EventId)
}

fn local_event_of<'a>(storage: &'a LocalStorage, id: &str) -> Option<&'a Event> {
    storage
        .get_event(local_id(id)?)
        .filter(|event| matches!(event.calendar, CalendarKey::Local(_)))
        .filter(|event| matches!(event.kind, EventKind::Event))
}

fn local_json(event: &Event, id: &str, occurrence: OffsetDateTime) -> Value {
    let (start, end) = match event.time {
        EventTime::AllDay { start, end } => {
            let date = occurrence.date();
            (format_date(date), format_date(date + (end - start)))
        }
        EventTime::Timed { start, end } => {
            (format_instant(occurrence), format_instant(occurrence + (end - start)))
        }
    };
    json!({
        "id": id,
        "title": event.summary,
        "start": start,
        "end": end,
        "description": event.description.clone().unwrap_or_default(),
        "location": event.location.clone().unwrap_or_default(),
    })
}

fn local_event(options: &Options) -> Outcome {
    let id = lookup_id("local", options)?;
    let storage = storage()?;
    let event = local_event_of(&storage, &id).ok_or_else(|| error(format!("event not found: {id}")))?;
    let event = local_json(event, &id, event.start());
    Ok(Change::Read(json!({"provider": "local", "event": with_object("local", event)})))
}

fn lookup_id(provider: &str, options: &Options) -> Result<String, Value> {
    match options.get("id") {
        Some(id) if options.len() == 1 && !id.is_empty() => Ok(id.clone()),
        _ => Err(error(format!("usage: calendar {provider}_event --id <event-id>"))),
    }
}

fn list(options: &Options) -> Outcome {
    let (Some(from), Some(to)) = (
        options.get("from").filter(|v| !v.is_empty()),
        options.get("to").filter(|v| !v.is_empty()),
    ) else {
        return Err(error(
            "usage: calendar list --from <datetime> --to <datetime> [--provider local|google|outlook]",
        ));
    };
    let provider = provider(options)?;
    let events = match provider {
        "local" => {
            let range = parse_instant(from)?..parse_instant(to)?;
            let storage = storage()?;
            let mut events: Vec<_> = storage
                .all_events()
                .into_iter()
                .filter(|event| matches!(event.calendar, CalendarKey::Local(_)))
                .filter(|event| matches!(event.kind, EventKind::Event))
                .flat_map(|event| {
                    let id = event.id.0.to_string();
                    event
                        .occurrences(range.clone())
                        .into_iter()
                        .map(move |at| (at, local_json(event, &id, at)))
                })
                .collect();
            events.sort_by_key(|(at, _)| *at);
            events.into_iter().map(|(_, event)| event).collect()
        }
        remote => {
            let remote = Remote::of(remote);
            let url = match remote {
                Remote::Google => format!(
                    "{GOOGLE_EVENTS}?{}",
                    query(&[
                        ("timeMin", from),
                        ("timeMax", to),
                        ("singleEvents", "true"),
                        ("orderBy", "startTime"),
                    ])
                ),
                Remote::Outlook => format!(
                    "https://graph.microsoft.com/v1.0/me/calendarview?{}",
                    query(&[
                        ("startDateTime", from),
                        ("endDateTime", to),
                        ("$orderby", "start/dateTime"),
                    ])
                ),
            };
            let data = remote.request("GET", &url, None, None)?;
            let items = data[remote.items_key()].as_array().cloned().unwrap_or_default();
            items.iter().map(|item| remote.event(item)).collect::<Vec<_>>()
        }
    };
    let count = events.len();
    let events: Vec<_> = events.into_iter().map(|event| with_object(provider, event)).collect();
    Ok(Change::Read(json!({
        "provider": provider, "from": from, "to": to, "events": events, "count": count,
    })))
}

fn create(options: &Options) -> Outcome {
    let Some(title) = options.get("title").filter(|v| !v.is_empty()) else {
        return Err(error("usage: calendar create --title <title> --start <datetime> [--end <datetime>] [--description <text>] [--location <text>] [--provider local|google|outlook]"));
    };
    let Some(start) = options.get("start").filter(|v| !v.is_empty()) else {
        return Err(error("usage: calendar create --title <title> --start <datetime> [--end <datetime>]"));
    };
    let end = options.get("end").filter(|v| !v.is_empty());
    let description = options.get("description").cloned().unwrap_or_default();
    let location = options.get("location").cloned().unwrap_or_default();
    let provider = provider(options)?;
    let event = match provider {
        "local" => {
            let time = event_time(parse_when(start)?, end.map(|end| parse_when(end)).transpose()?)?;
            let mut storage = storage()?;
            let calendar = default_calendar(&mut storage)?;
            let mut event = new_event(calendar, EventKind::Event, title.clone(), time);
            event.description = non_empty(&description);
            event.location = non_empty(&location);
            let id = event.id.0.to_string();
            let start = event.start();
            let value = local_json(&event, &id, start);
            storage.create_event(event).map_err(write_error)?;
            value
        }
        remote => {
            let remote = Remote::of(remote);
            let end = match end {
                Some(end) => end.clone(),
                None => default_end(start),
            };
            let fields = Options::from([
                ("title".into(), title.clone()),
                ("start".into(), start.clone()),
                ("end".into(), end),
                ("description".into(), description),
                ("location".into(), location),
            ]);
            let data = remote.request("POST", remote.collection(), Some(remote.body(&fields)), None)?;
            remote.event(&data)
        }
    };
    let result = json!({"created": true, "provider": provider, "event": with_object(provider, event)});
    let activity = event_activity("create", provider, &result);
    Ok(Change::Write(result, activity))
}

fn default_end(start: &str) -> String {
    match OffsetDateTime::parse(&start.replace('Z', "+00:00"), &Rfc3339) {
        Ok(at) => format_instant(at + Duration::hours(1)),
        Err(_) => match parse_when(start) {
            Ok(When::At(at)) => format_instant(at + Duration::hours(1)),
            _ => start.to_owned(),
        },
    }
}

const EVENT_FIELDS: [&str; 5] = ["title", "start", "end", "description", "location"];

fn update(options: &Options) -> Outcome {
    let Some(id) = options.get("id").filter(|v| !v.is_empty()) else {
        return Err(error("usage: calendar update --id <event-id> [--title <title>] [--start <datetime>] [--end <datetime>] [--description <text>] [--provider local|google|outlook]"));
    };
    let provider = provider(options)?;
    let fields: Options = options
        .iter()
        .filter(|(key, _)| EVENT_FIELDS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let event = match provider {
        "local" => {
            let mut storage = storage()?;
            let not_found = || error(format!("event not found: {id}"));
            let mut event = local_event_of(&storage, id).cloned().ok_or_else(not_found)?;
            if fields.is_empty() {
                json!({"id": id})
            } else {
                apply_event_fields(&mut event, &fields)?;
                touch(&mut event);
                let value = local_json(&event, id, event.start());
                storage.update_event(event).map_err(write_error)?;
                value
            }
        }
        remote => {
            let remote = Remote::of(remote);
            remote.token()?;
            let url = format!("{}/{}", remote.collection(), encode(id, true));
            let data = remote.request("PATCH", &url, Some(remote.body(&fields)), None)?;
            remote.event(&data)
        }
    };
    let result = json!({"updated": true, "provider": provider, "event": with_object(provider, event)});
    let activity = event_activity("update", provider, &result);
    Ok(Change::Write(result, activity))
}

fn apply_event_fields(event: &mut Event, fields: &Options) -> Result<(), Value> {
    if let Some(title) = fields.get("title") {
        event.summary = title.clone();
    }
    if let Some(description) = fields.get("description") {
        event.description = non_empty(description);
    }
    if let Some(location) = fields.get("location") {
        event.location = non_empty(location);
    }
    let (old_start, old_end) = match event.time {
        EventTime::AllDay { start, end } => (When::Date(start), When::Date(end)),
        EventTime::Timed { start, end } => (When::At(start), When::At(end)),
    };
    let start = fields.get("start").map(|v| parse_when(v)).transpose()?;
    let end = fields.get("end").map(|v| parse_when(v)).transpose()?;
    if start.is_none() && end.is_none() {
        return Ok(());
    }
    let end = match (start, end, old_start, old_end) {
        (_, Some(end), _, _) => Some(end),
        (Some(When::Date(new)), None, When::Date(start), When::Date(end)) => Some(When::Date(new + (end - start))),
        (Some(When::At(new)), None, When::At(start), When::At(end)) => Some(When::At(new + (end - start))),
        _ => None,
    };
    event.time = event_time(start.unwrap_or(old_start), end)?;
    Ok(())
}

fn delete(options: &Options) -> Outcome {
    let Some(id) = options.get("id").filter(|v| !v.is_empty()) else {
        return Err(error("usage: calendar delete --id <event-id> [--provider local|google|outlook]"));
    };
    let provider = provider(options)?;
    match provider {
        "local" => {
            let mut storage = storage()?;
            let event = local_event_of(&storage, id).ok_or_else(|| error(format!("event not found: {id}")))?;
            storage.delete_event(event.id).map_err(write_error)?;
        }
        remote => {
            let remote = Remote::of(remote);
            let url = format!("{}/{}", remote.collection(), encode(id, true));
            remote.request("DELETE", &url, None, None)?;
        }
    }
    let result = json!({"deleted": true, "provider": provider, "id": id});
    let activity = event_activity("delete", provider, &result);
    Ok(Change::Write(result, activity))
}

// ---------------------------------------------------------------------------
// Remote providers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Remote {
    Google,
    Outlook,
}

impl Remote {
    fn of(provider: &str) -> Self {
        if provider == "google" {
            Self::Google
        } else {
            Self::Outlook
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Outlook => "outlook",
        }
    }

    fn collection(self) -> &'static str {
        match self {
            Self::Google => GOOGLE_EVENTS,
            Self::Outlook => OUTLOOK_EVENTS,
        }
    }

    fn items_key(self) -> &'static str {
        match self {
            Self::Google => "items",
            Self::Outlook => "value",
        }
    }

    fn token(self) -> Result<String, Value> {
        let (provider, name) = match self {
            Self::Google => (Provider::Google, accounts::GOOGLE_TOKEN),
            Self::Outlook => (Provider::Microsoft, accounts::MICROSOFT_TOKEN),
        };
        accounts::load_token(provider)
            .ok_or_else(|| self.auth_error(&format!("{name} is unavailable")))
    }

    fn auth_error(self, detail: &str) -> Value {
        let (title, oauth) = match self {
            Self::Google => ("Google Calendar", "google"),
            Self::Outlook => ("Outlook Calendar", "microsoft"),
        };
        json!({
            "error": format!("{title} authorization is required or has expired"),
            "provider": self.id(),
            "auth_required": true,
            "retryable": false,
            "detail": detail,
            "setup": {
                "interactive_oauth_available": true,
                "agent_action": {"tool": "yu_oauth_login", "input": {"provider": oauth}},
                "login_command": format!("yu credential oauth-login {oauth}"),
                "message": "The system Agent should start the trusted browser authorization with setup.agent_action. The login command is a terminal fallback.",
            },
        })
    }

    fn request(self, method: &str, url: &str, body: Option<Value>, if_match: Option<&str>) -> Result<Value, Value> {
        let token = self.token()?;
        let client = reqwest::blocking::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|err| error(format!("API request failed: {err}")))?;
        let method = reqwest::Method::from_bytes(method.as_bytes()).expect("valid HTTP method");
        let mut request = client.request(method, url).bearer_auth(token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        if let Some(etag) = if_match {
            if etag.len() > 512 || etag.contains(['\r', '\n']) {
                return Err(error("invalid event revision header"));
            }
            request = request.header("If-Match", etag);
        }
        let response = request
            .send()
            .map_err(|err| error(format!("API request failed: {err}")))?;
        let status = response.status();
        if status.as_u16() == 401 {
            return Err(self.auth_error("API request failed (401)"));
        }
        if !status.is_success() {
            return Err(json!({
                "error": format!("API request failed ({})", status.as_u16()),
                "detail": status.canonical_reason().unwrap_or_default(),
            }));
        }
        if status.as_u16() == 204 {
            return Ok(json!({}));
        }
        let text = response
            .text()
            .map_err(|err| error(format!("API request failed: {err}")))?;
        if text.trim().is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&text).map_err(|err| error(format!("API request failed: {err}")))
    }

    fn body(self, fields: &Options) -> Value {
        let mut body = serde_json::Map::new();
        match self {
            Self::Google => {
                for (key, value) in fields {
                    let (name, value) = match key.as_str() {
                        "title" => ("summary", json!(value)),
                        "start" => ("start", json!({"dateTime": value})),
                        "end" => ("end", json!({"dateTime": value})),
                        "description" => ("description", json!(value)),
                        "location" => ("location", json!(value)),
                        _ => continue,
                    };
                    body.insert(name.into(), value);
                }
            }
            Self::Outlook => {
                for (key, value) in fields {
                    let (name, value) = match key.as_str() {
                        "title" => ("subject", json!(value)),
                        "start" => ("start", json!({"dateTime": value, "timeZone": "UTC"})),
                        "end" => ("end", json!({"dateTime": value, "timeZone": "UTC"})),
                        "description" => ("body", json!({"contentType": "text", "content": value})),
                        "location" => ("location", json!({"displayName": value})),
                        _ => continue,
                    };
                    body.insert(name.into(), value);
                }
            }
        }
        Value::Object(body)
    }

    fn event(self, item: &Value) -> Value {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let attendees = item["attendees"].as_array().cloned().unwrap_or_default();
        match self {
            Self::Google => json!({
                "id": text(&item["id"]),
                "title": text(&item["summary"]),
                "start": text(item["start"].get("dateTime").unwrap_or(&item["start"]["date"])),
                "end": text(item["end"].get("dateTime").unwrap_or(&item["end"]["date"])),
                "description": text(&item["description"]),
                "location": text(&item["location"]),
                "attendees": attendees.iter().map(|a| json!({
                    "email": text(&a["email"]),
                    "response": a["responseStatus"].as_str().unwrap_or("needsAction"),
                })).collect::<Vec<_>>(),
            }),
            Self::Outlook => json!({
                "id": text(&item["id"]),
                "title": text(&item["subject"]),
                "start": text(&item["start"]["dateTime"]),
                "end": text(&item["end"]["dateTime"]),
                "description": text(&item["bodyPreview"]),
                "location": text(&item["location"]["displayName"]),
                "attendees": attendees.iter().map(|a| json!({
                    "email": text(&a["emailAddress"]["address"]),
                    "response": a["status"]["response"].as_str().unwrap_or("notResponded"),
                })).collect::<Vec<_>>(),
            }),
        }
    }
}

fn encode(value: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~".contains(&byte) || (keep_slash && byte == b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key, false), encode(value, false)))
        .collect::<Vec<_>>()
        .join("&")
}

fn remote_event(remote: Remote, options: &Options) -> Outcome {
    let id = lookup_id(remote.id(), options)?;
    let url = format!("{}/{}", remote.collection(), encode(&id, false));
    let data = remote.request("GET", &url, None, None)?;
    let event = with_object(remote.id(), remote.event(&data));
    Ok(Change::Read(json!({"provider": remote.id(), "event": event})))
}

fn required<'a>(options: &'a Options, names: &[&str], prefix: &str) -> Result<Vec<&'a String>, Value> {
    let missing: Vec<_> = names
        .iter()
        .filter(|name| !options.contains_key(**name))
        .map(|name| format!("--{name}"))
        .collect();
    if !missing.is_empty() {
        return Err(error(format!("{prefix}the following arguments are required: {}", missing.join(", "))));
    }
    Ok(names.iter().map(|name| &options[*name]).collect())
}

fn meeting_times(start: &str, end: &str) -> Result<(OffsetDateTime, OffsetDateTime), String> {
    let parse = |value: &str| OffsetDateTime::parse(&value.replace('Z', "+00:00"), &Rfc3339);
    match (parse(start), parse(end)) {
        (Ok(start), Ok(end)) if end > start => Ok((start, end)),
        _ => Err("meeting times require offsets and end must follow start".into()),
    }
}

fn invite(options: &Options) -> Outcome {
    let prefix = "invalid invitation: ";
    let values = required(options, &["provider", "title", "start", "end", "attendees", "confirm"], prefix)?;
    let [provider, title, start, end, attendees, confirm] = values[..] else { unreachable!() };
    let remote = match provider.as_str() {
        "google" | "outlook" => Remote::of(provider),
        _ => return Err(error(format!("{prefix}--provider must be google or outlook"))),
    };
    if confirm != "true" {
        return Err(error(format!("{prefix}meeting invitations require explicit confirmation")));
    }
    let invalid_attendees = || error(format!("{prefix}attendees must be a JSON array of 1..100 distinct email addresses"));
    let attendees: Vec<String> = serde_json::from_str::<Vec<Value>>(attendees)
        .map_err(|_| invalid_attendees())?
        .into_iter()
        .map(|value| value.as_str().map(str::to_owned).ok_or_else(invalid_attendees))
        .collect::<Result<_, _>>()?;
    let distinct: HashSet<_> = attendees.iter().map(|address| address.to_lowercase()).collect();
    if !(1..=100).contains(&attendees.len())
        || distinct.len() != attendees.len()
        || attendees.iter().any(|address| {
            !address.contains('@') || address.trim() != address || address.chars().any(char::is_whitespace)
        })
    {
        return Err(invalid_attendees());
    }
    let (start_at, end_at) = meeting_times(start, end).map_err(|err| error(format!("{prefix}{err}")))?;
    let description = options.get("description").cloned().unwrap_or_default();
    let location = options.get("location").cloned().unwrap_or_default();
    let (url, body) = match remote {
        Remote::Google => (
            format!("{GOOGLE_EVENTS}?sendUpdates=all"),
            json!({
                "summary": title, "start": {"dateTime": start}, "end": {"dateTime": end},
                "description": description, "location": location,
                "attendees": attendees.iter().map(|email| json!({"email": email})).collect::<Vec<_>>(),
            }),
        ),
        Remote::Outlook => {
            let naive = |at: OffsetDateTime| {
                let text = format_instant(at);
                let mut text = text.trim_end_matches('Z').to_owned();
                let nanos = at.to_offset(UtcOffset::UTC).microsecond();
                if nanos != 0 {
                    text.push_str(&format!(".{nanos:06}"));
                }
                text
            };
            (
                OUTLOOK_EVENTS.to_owned(),
                json!({
                    "subject": title,
                    "start": {"dateTime": naive(start_at), "timeZone": "UTC"},
                    "end": {"dateTime": naive(end_at), "timeZone": "UTC"},
                    "body": {"contentType": "Text", "content": description},
                    "location": {"displayName": location},
                    "attendees": attendees.iter().map(|address| json!({
                        "emailAddress": {"address": address}, "type": "required",
                    })).collect::<Vec<_>>(),
                }),
            )
        }
    };
    let data = remote.request("POST", &url, Some(body), None)?;
    let event = remote.event(&data);
    if event["id"].as_str().is_none_or(str::is_empty) {
        return Err(json!({"error": "provider did not return a created meeting ID", "indeterminate": true}));
    }
    let result = json!({
        "provider": remote.id(), "event": with_object(remote.id(), event),
        "invitations_requested": true, "delivery_confirmed": false,
    });
    let activity = event_activity("invite", remote.id(), &result);
    Ok(Change::Write(result, activity))
}

fn respond(options: &Options) -> Outcome {
    let prefix = "invalid meeting response: ";
    let values = required(options, &["provider", "id", "response", "confirm"], prefix)?;
    let [provider, id, response, confirm] = values[..] else { unreachable!() };
    let remote = match provider.as_str() {
        "google" | "outlook" => Remote::of(provider),
        _ => return Err(error(format!("{prefix}--provider must be google or outlook"))),
    };
    if !matches!(response.as_str(), "accepted" | "tentative" | "declined") {
        return Err(error(format!("{prefix}--response must be accepted, tentative, or declined")));
    }
    if id.is_empty() || id.chars().any(char::is_control) || id.len() > 1024 {
        return Err(error(format!("{prefix}invalid App object reference")));
    }
    if confirm != "true" {
        return Err(error(format!("{prefix}meeting responses require explicit confirmation")));
    }
    let comment = options.get("comment").cloned().unwrap_or_default();
    let encoded = encode(id, false);
    match remote {
        Remote::Google => {
            let url = format!("{GOOGLE_EVENTS}/{encoded}");
            let event = remote.request("GET", &url, None, None)?;
            let mut attendees = event["attendees"].as_array().cloned().unwrap_or_default();
            let own: Vec<_> = attendees
                .iter()
                .enumerate()
                .filter(|(_, attendee)| attendee["self"] == json!(true))
                .map(|(index, _)| index)
                .collect();
            let [own] = own[..] else {
                return Err(error("the authorized calendar owner is not one unambiguous attendee"));
            };
            attendees[own]["responseStatus"] = json!(response);
            if !comment.is_empty() {
                attendees[own]["comment"] = json!(comment);
            }
            remote.request(
                "PATCH",
                &format!("{url}?sendUpdates=all"),
                Some(json!({"attendees": attendees})),
                event["etag"].as_str(),
            )?;
        }
        Remote::Outlook => {
            let action = match response.as_str() {
                "accepted" => "accept",
                "tentative" => "tentativelyAccept",
                _ => "decline",
            };
            remote.request(
                "POST",
                &format!("{OUTLOOK_EVENTS}/{encoded}/{action}"),
                Some(json!({"comment": comment, "sendResponse": true})),
                None,
            )?;
        }
    }
    let result = json!({
        "provider": remote.id(), "id": id, "response": response,
        "object": reference(&format!("{}-event", remote.id()), id),
        "notification_requested": true, "delivery_confirmed": false,
    });
    let activity = event_activity("respond", remote.id(), &result);
    Ok(Change::Write(result, activity))
}

// ---------------------------------------------------------------------------
// Email invitations
// ---------------------------------------------------------------------------

/// Apply an invitation Email confirmed; source and organizer come from the
/// trusted call context, never from the invitation itself.
pub fn import_invite(
    ics: &str,
    response: Option<&str>,
    source: &str,
    organizer: &str,
) -> Result<Value, String> {
    let fail = |code: &str, message: &str| format!("{code}: {message}");
    let unverified = || fail("invite_not_applicable", "invitation source could not be verified");
    if source.is_empty()
        || source.chars().count() > 256
        || source.trim() != source
        || source.chars().any(|c| c.is_control())
    {
        return Err(unverified());
    }
    let organizer = normalize_mailbox(organizer).map_err(|_| unverified())?;
    let invitation = parse_invitation(ics).map_err(|err| fail("invalid_invitation", &err))?;
    let status = match (&invitation.fields, response) {
        (None, None) => "cancelled",
        (None, Some(_)) => return Err(fail("invalid_invitation", "cancellation does not take a response")),
        (Some(fields), response) => {
            let status = match response {
                Some("accept") => "accepted",
                Some("tentative") => "tentative",
                Some("decline") => "declined",
                _ => return Err(fail("invalid_invitation", "invitation response must be accept, tentative, or decline")),
            };
            meeting_times(&fields.start, &fields.end).map_err(|err| fail("invalid_invitation", &err))?;
            status
        }
    };
    if invitation.organizer != organizer {
        return Err(unverified());
    }
    let digest = |value: Value| hex::encode(Sha256::digest(value.to_string()));
    let invite_key = digest(json!([source, organizer, invitation.uid]));
    let content = digest(json!([invitation.fields, invitation.attendees]));

    let root = yuos_sdk::app::data_dir().map_err(|err| err.to_string())?.join("calendar");
    std::fs::create_dir_all(&root).map_err(|err| err.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("invite-imports.json"))
        .map_err(|err| err.to_string())?;
    file.lock().map_err(|err| err.to_string())?;
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(|err| err.to_string())?;
    let mut receipts: BTreeMap<String, Value> = if text.trim().is_empty() {
        BTreeMap::new()
    } else {
        serde_json::from_str(&text).map_err(|err| err.to_string())?
    };

    let current = receipts.get(&invite_key).cloned();
    let event_id = match &current {
        None if status == "cancelled" => {
            return Err(fail("invite_not_applicable", "no matching invitation to cancel"));
        }
        None => format!("evt-invite-{}", Uuid::new_v4().simple()),
        Some(receipt) => {
            let sequence = receipt["sequence"].as_i64().unwrap_or_default();
            if invitation.sequence < sequence {
                return Err(fail("stale_invitation", "a newer invitation is already recorded"));
            }
            let event_id = receipt["event_id"].as_str().unwrap_or_default().to_owned();
            if invitation.sequence == sequence {
                if receipt["status"] != json!(status) || receipt["content_digest"] != json!(content) {
                    return Err(fail("invitation_conflict", "invitation differs at the recorded sequence"));
                }
                return Ok(json!({"event_id": event_id, "status": status}));
            }
            event_id
        }
    };

    let mut storage = storage().map_err(|err| err["error"].as_str().unwrap_or_default().to_owned())?;
    let id = local_id(&event_id).ok_or_else(|| "invalid receipt".to_string())?;
    let existing = storage.get_event(id).cloned();
    if matches!(status, "cancelled" | "declined") {
        if existing.is_some() {
            storage.delete_event(id).map_err(|err| err.to_string())?;
        }
    } else {
        let fields = invitation.fields.as_ref().expect("an invitation has fields");
        let time = event_time(
            When::At(parse_instant(&fields.start).map_err(|_| "invalid invitation time".to_string())?),
            Some(When::At(parse_instant(&fields.end).map_err(|_| "invalid invitation time".to_string())?)),
        )
        .map_err(|_| "invalid invitation time".to_string())?;
        let mut event = match existing {
            Some(mut event) => {
                touch(&mut event);
                event
            }
            None => {
                let calendar = default_calendar(&mut storage)
                    .map_err(|err| err["error"].as_str().unwrap_or_default().to_owned())?;
                let mut event = new_event(calendar, EventKind::Event, String::new(), time.clone());
                event.id = id;
                event.ics_uid = Some(invitation.uid.clone());
                event
            }
        };
        event.summary = fields.title.clone();
        event.description = non_empty(&fields.description);
        event.location = non_empty(&fields.location);
        event.time = time;
        storage.create_event(event).map_err(|err| err.to_string())?;
    }
    receipts.insert(
        invite_key,
        json!({"sequence": invitation.sequence, "status": status, "content_digest": content, "event_id": event_id}),
    );
    let text = serde_json::to_string(&receipts).map_err(|err| err.to_string())?;
    file.set_len(0).map_err(|err| err.to_string())?;
    file.rewind().map_err(|err| err.to_string())?;
    file.write_all(text.as_bytes()).map_err(|err| err.to_string())?;
    file.sync_all().map_err(|err| err.to_string())?;
    Ok(json!({"event_id": event_id, "status": status}))
}

// ---------------------------------------------------------------------------
// Tasks
// ---------------------------------------------------------------------------

fn details(event: &Event) -> &TaskDetails {
    match &event.kind {
        EventKind::Task(details) => details,
        EventKind::Event => unreachable!("only tasks reach task operations"),
    }
}

fn details_mut(event: &mut Event) -> &mut TaskDetails {
    match &mut event.kind {
        EventKind::Task(details) => details,
        EventKind::Event => unreachable!("only tasks reach task operations"),
    }
}

fn all_tasks(storage: &LocalStorage) -> Vec<&Event> {
    storage
        .all_events()
        .into_iter()
        .filter(|event| matches!(event.calendar, CalendarKey::Local(_)))
        .filter(|event| matches!(event.kind, EventKind::Task(_)))
        .collect()
}

fn find_task(storage: &LocalStorage, id: &str) -> Result<Event, Value> {
    Uuid::parse_str(id)
        .ok()
        .and_then(|id| storage.get_event(EventId(id)))
        .filter(|event| matches!(event.calendar, CalendarKey::Local(_)))
        .filter(|event| matches!(event.kind, EventKind::Task(_)))
        .cloned()
        .ok_or_else(|| error(format!("task not found: {id}")))
}

fn task_id(options: &Options, usage: &str) -> Result<String, Value> {
    options
        .get("id")
        .filter(|id| !id.is_empty())
        .cloned()
        .ok_or_else(|| error(format!("usage: calendar {usage}")))
}

fn format_due(event: &Event) -> Option<String> {
    let due = details(event).due?;
    Some(match event.time {
        EventTime::AllDay { .. } => format_date(due.date()),
        EventTime::Timed { .. } => format_instant(due),
    })
}

pub fn task_json(storage: &LocalStorage, event: &Event) -> Value {
    let details = details(event);
    let id = event.id.0.to_string();
    let subtasks: Vec<_> = all_tasks(storage)
        .into_iter()
        .filter(|task| self::details(task).parent == Some(event.id))
        .filter(|task| self::details(task).deleted_at.is_none())
        .map(|task| task.id.0.to_string())
        .collect();
    let list = match &event.calendar {
        CalendarKey::Local(id) => id.0.to_string(),
        CalendarKey::Remote { .. } => String::new(),
    };
    json!({
        "id": id,
        "title": event.summary,
        "notes": event.description.clone().unwrap_or_default(),
        "list": list,
        "due": format_due(event),
        "completed": details.completed_at.is_some(),
        "completed_at": details.completed_at.map(format_instant),
        "priority": TaskPriority::from_ics(details.priority).id(),
        "favorite": details.favorite,
        "today": details.today,
        "tags": details.tags,
        "parent": details.parent.map(|parent| parent.0.to_string()),
        "subtasks": subtasks,
        "reminders": event.reminders.iter().map(|r| r.minutes_before).collect::<Vec<_>>(),
        "deleted": details.deleted_at.is_some(),
        "object": reference("task", &id),
    })
}

fn lists() -> Outcome {
    let storage = storage()?;
    let mut lists: Vec<_> = storage
        .list_calendars()
        .into_iter()
        .filter(|calendar| !calendar.archived)
        .collect();
    lists.sort_by_key(|calendar| calendar.name.to_lowercase());
    let lists: Vec<_> = lists
        .into_iter()
        .map(|calendar| {
            json!({
                "id": calendar.id.0.to_string(), "name": calendar.name,
                "color": calendar.color, "visible": calendar.visible,
            })
        })
        .collect();
    Ok(Change::Read(json!({"count": lists.len(), "lists": lists})))
}

/// Whether a task belongs to a task view, as upstream Tasks defines them.
pub fn in_view(event: &Event, view: &str, today: Date) -> bool {
    let details = details(event);
    let deleted = details.deleted_at.is_some();
    let done = details.completed_at.is_some();
    match view {
        "trash" => deleted,
        "completed" => done && !deleted,
        "favorites" => details.favorite && !deleted,
        "today" => {
            !deleted && !done && (details.today || details.due.is_some_and(|due| due.date() <= today))
        }
        _ => !deleted,
    }
}

pub fn task_order(event: &Event) -> impl Ord {
    let details = details(event);
    (
        details.completed_at.is_some(),
        TaskPriority::from_ics(details.priority),
        details.due.is_none(),
        details.due,
        event.summary.to_lowercase(),
    )
}

fn tasks(options: &Options) -> Outcome {
    let view = options.get("view").map_or("all", String::as_str);
    if !matches!(view, "all" | "today" | "favorites" | "completed" | "trash") {
        return Err(error("view must be all, today, favorites, completed, or trash"));
    }
    let query = options.get("query").map(|q| q.to_lowercase()).unwrap_or_default();
    let list = options.get("list").filter(|list| !list.is_empty());
    let storage = storage()?;
    let today = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc()).date();
    let mut tasks: Vec<_> = all_tasks(&storage)
        .into_iter()
        .filter(|event| in_view(event, view, today))
        .filter(|event| list.is_none_or(|list| matches!(&event.calendar, CalendarKey::Local(id) if id.0.to_string() == list.as_str())))
        .filter(|event| query.is_empty() || matches_query(event, &query))
        .collect();
    tasks.sort_by_key(|event| task_order(event));
    let tasks: Vec<_> = tasks.into_iter().map(|event| task_json(&storage, event)).collect();
    Ok(Change::Read(json!({"view": view, "count": tasks.len(), "tasks": tasks})))
}

pub fn matches_query(event: &Event, query: &str) -> bool {
    event.summary.to_lowercase().contains(query)
        || event.description.as_deref().is_some_and(|notes| notes.to_lowercase().contains(query))
        || details(event).tags.iter().any(|tag| tag.to_lowercase().contains(query))
}

fn task(options: &Options) -> Outcome {
    let id = task_id(options, "task --id <task-id>")?;
    let storage = storage()?;
    let event = find_task(&storage, &id)?;
    Ok(Change::Read(json!({"task": task_json(&storage, &event)})))
}

fn flag(options: &Options, name: &str) -> Result<Option<bool>, Value> {
    match options.get(name).map(String::as_str) {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(error(format!("--{} requires a boolean value", name.replace('_', "-")))),
    }
}

fn task_time(due: Option<When>) -> (EventTime, Option<OffsetDateTime>) {
    match due {
        Some(When::Date(date)) => (
            EventTime::AllDay { start: date, end: date.next_day().unwrap_or(date) },
            Some(date.midnight().assume_utc()),
        ),
        Some(When::At(at)) => (
            EventTime::Timed { start: at, end: at + Duration::hours(1) },
            Some(at),
        ),
        None => {
            let today = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc()).date();
            (
                EventTime::AllDay { start: today, end: today.next_day().unwrap_or(today) },
                None,
            )
        }
    }
}

/// Apply task fields shared by create and update.
fn apply_task_fields(storage: &LocalStorage, event: &mut Event, options: &Options) -> Result<(), Value> {
    if let Some(title) = options.get("title") {
        if title.trim().is_empty() {
            return Err(error("task title must not be empty"));
        }
        event.summary = title.clone();
    }
    if let Some(notes) = options.get("notes") {
        event.description = non_empty(notes);
    }
    if flag(options, "clear_due")? == Some(true) {
        let (time, _) = task_time(None);
        event.time = time;
        details_mut(event).due = None;
    } else if let Some(due) = options.get("due").filter(|due| !due.is_empty()) {
        let (time, due) = task_time(Some(parse_when(due)?));
        event.time = time;
        details_mut(event).due = due;
    }
    if let Some(priority) = options.get("priority") {
        let priority = TaskPriority::parse(priority)
            .ok_or_else(|| error("priority must be high, normal, or low"))?;
        details_mut(event).priority = priority.to_ics();
    }
    if let Some(favorite) = flag(options, "favorite")? {
        details_mut(event).favorite = favorite;
    }
    if let Some(today) = flag(options, "today")? {
        details_mut(event).today = today;
    }
    if let Some(tags) = options.get("tags") {
        details_mut(event).tags = tags
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect();
    }
    if let Some(reminders) = options.get("reminders") {
        event.reminders = reminders
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                value
                    .parse::<i64>()
                    .ok()
                    .filter(|minutes| *minutes >= 0)
                    .map(|minutes_before| Reminder { minutes_before })
                    .ok_or_else(|| error("reminders must be comma-separated minutes before the due time"))
            })
            .collect::<Result<_, _>>()?;
    }
    if let Some(parent) = options.get("parent") {
        details_mut(event).parent = if parent.is_empty() {
            None
        } else {
            let parent = find_task(storage, parent)?;
            if details(&parent).deleted_at.is_some() {
                return Err(error("parent task is in the trash"));
            }
            let mut cursor = Some(parent.id);
            while let Some(id) = cursor {
                if id == event.id {
                    return Err(error("a task cannot be its own subtask"));
                }
                cursor = storage.get_event(id).and_then(|task| match &task.kind {
                    EventKind::Task(details) => details.parent,
                    EventKind::Event => None,
                });
            }
            if event.calendar != parent.calendar {
                return Err(error("a subtask must be in its parent's list"));
            }
            Some(parent.id)
        };
    }
    if let Some(completed) = flag(options, "completed")? {
        let details = details_mut(event);
        details.completed_at = match (completed, details.completed_at) {
            (true, Some(at)) => Some(at),
            (true, None) => Some(OffsetDateTime::now_utc()),
            (false, _) => None,
        };
    }
    Ok(())
}

fn task_write(storage: &mut LocalStorage, event: Event, kind: &str) -> Outcome {
    let activity = task_activity(kind, &event);
    let id = event.id;
    storage.create_event(event).map_err(write_error)?;
    let event = storage.get_event(id).cloned().ok_or_else(|| error("task was not stored"))?;
    let result = json!({"task": task_json(storage, &event)});
    Ok(Change::Write(result, Some(activity)))
}

fn task_create(options: &Options) -> Outcome {
    if options.get("title").is_none_or(|title| title.trim().is_empty()) {
        return Err(error("usage: calendar task_create --title <title> [--notes <text>] [--due <date|datetime>] [--priority high|normal|low] [--list <list-id>] [--parent <task-id>]"));
    }
    let mut storage = storage()?;
    let calendar = match options.get("list").filter(|list| !list.is_empty()) {
        Some(list) => Uuid::parse_str(list)
            .ok()
            .map(CalendarId)
            .filter(|id| storage.get_calendar(*id).is_some_and(|meta| !meta.archived))
            .ok_or_else(|| error(format!("list not found: {list}")))?,
        None => match options.get("parent").filter(|parent| !parent.is_empty()) {
            Some(parent) => match find_task(&storage, parent)?.calendar {
                CalendarKey::Local(id) => id,
                CalendarKey::Remote { .. } => unreachable!("tasks are local"),
            },
            None => default_calendar(&mut storage)?,
        },
    };
    let (time, _) = task_time(None);
    let mut event = new_event(calendar, EventKind::Task(TaskDetails::default()), String::new(), time);
    apply_task_fields(&storage, &mut event, options)?;
    task_write(&mut storage, event, "created")
}

fn task_update(options: &Options) -> Outcome {
    let id = task_id(options, "task_update --id <task-id> [--title <title>] [--notes <text>] [--due <date|datetime>] [--clear-due] [--priority high|normal|low] [--favorite] [--today] [--tags <a,b>] [--parent <task-id>] [--completed]")?;
    let mut storage = storage()?;
    let mut event = find_task(&storage, &id)?;
    if details(&event).deleted_at.is_some() {
        return Err(error("task is in the trash; restore it first"));
    }
    let was_completed = details(&event).completed_at.is_some();
    apply_task_fields(&storage, &mut event, options)?;
    touch(&mut event);
    let kind = if !was_completed && details(&event).completed_at.is_some() {
        "completed"
    } else {
        "updated"
    };
    task_write(&mut storage, event, kind)
}

fn task_complete(options: &Options) -> Outcome {
    let id = task_id(options, "task_complete --id <task-id> [--completed=false]")?;
    let completed = options.get("completed").cloned().unwrap_or_else(|| "true".into());
    task_update(&Options::from([("id".into(), id), ("completed".into(), completed)]))
}

fn descendants(storage: &LocalStorage, root: EventId) -> Vec<Event> {
    let tasks = all_tasks(storage);
    let mut ids = vec![root];
    let mut index = 0;
    while index < ids.len() {
        let parent = ids[index];
        ids.extend(
            tasks
                .iter()
                .filter(|task| details(task).parent == Some(parent))
                .map(|task| task.id),
        );
        index += 1;
    }
    ids.into_iter()
        .filter_map(|id| storage.get_event(id).cloned())
        .collect()
}

fn task_delete(options: &Options) -> Outcome {
    let id = task_id(options, "task_delete --id <task-id> [--permanent]")?;
    let permanent = flag(options, "permanent")? == Some(true);
    let mut storage = storage()?;
    let event = find_task(&storage, &id)?;
    let trashed = details(&event).deleted_at.is_some();
    let activity = task_activity("deleted", &event);
    if permanent {
        if !trashed {
            return Err(error("move the task to the trash before deleting it permanently"));
        }
        for task in descendants(&storage, event.id).into_iter().rev() {
            storage.delete_event(task.id).map_err(write_error)?;
        }
        let result = json!({"deleted": true, "permanent": true, "id": id});
        return Ok(Change::Write(result, Some(activity)));
    }
    if trashed {
        return Ok(Change::Read(json!({"task": task_json(&storage, &event)})));
    }
    let now = OffsetDateTime::now_utc();
    for mut task in descendants(&storage, event.id) {
        if details(&task).deleted_at.is_none() {
            details_mut(&mut task).deleted_at = Some(now);
            touch(&mut task);
            storage.update_event(task).map_err(write_error)?;
        }
    }
    let event = storage.get_event(event.id).cloned().ok_or_else(|| error("task was not stored"))?;
    let activity = task_activity("deleted", &event);
    Ok(Change::Write(json!({"task": task_json(&storage, &event)}), Some(activity)))
}

fn task_restore(options: &Options) -> Outcome {
    let id = task_id(options, "task_restore --id <task-id>")?;
    let mut storage = storage()?;
    let event = find_task(&storage, &id)?;
    let Some(deleted_at) = details(&event).deleted_at else {
        return Ok(Change::Read(json!({"task": task_json(&storage, &event)})));
    };
    for mut task in descendants(&storage, event.id) {
        if details(&task).deleted_at == Some(deleted_at) || task.id == event.id {
            details_mut(&mut task).deleted_at = None;
            if task.id == event.id {
                let parent_trashed = details(&task)
                    .parent
                    .and_then(|parent| storage.get_event(parent))
                    .is_none_or(|parent| matches!(&parent.kind, EventKind::Task(d) if d.deleted_at.is_some()));
                if parent_trashed {
                    details_mut(&mut task).parent = None;
                }
            }
            touch(&mut task);
            storage.update_event(task).map_err(write_error)?;
        }
    }
    let event = storage.get_event(event.id).cloned().ok_or_else(|| error("task was not stored"))?;
    task_write_read(&storage, &event)
}

fn task_write_read(storage: &LocalStorage, event: &Event) -> Outcome {
    let activity = task_activity("restored", event);
    Ok(Change::Write(json!({"task": task_json(storage, event)}), Some(activity)))
}
